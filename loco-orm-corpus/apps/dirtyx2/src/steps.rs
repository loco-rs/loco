//! Dirtyx2 steps D01..D16 (D2802): `changes_to_save`, `attributes_in_database`, `will_save_change_to_x?(from:, to:)`, restore and clear,
//! JSON and string values changed "in place", `saved_change_to_x?` after a reload, equal values in another type.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::write::dirty::AttributeChange;
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::schema::Note;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "D01" => d01, "D02" => d02, "D03" => d03, "D04" => d04, "D05" => d05, "D06" => d06, "D07" => d07, "D08" => d08,
    "D09" => d09, "D10" => d10, "D11" => d11, "D12" => d12, "D13" => d13, "D14" => d14, "D15" => d15, "D16" => d16, "D17" => d17, "D18" => d18,
}

fn dec(d: &Decimal) -> Value {
    json!(rust_decimal::prelude::ToPrimitive::to_f64(d))
}
fn jv(j: &Json<Value>) -> Value {
    j.0.clone()
}
fn p<T>(was: Option<T>, now: Option<T>, f: impl Fn(T) -> Value) -> Value {
    json!([was.map_or(Value::Null, &f), now.map_or(Value::Null, &f)])
}

/// `{column: [was, now]}` of a list of changes (Rails `changes`), in column order.
fn dump(changes: &[AttributeChange<Note>]) -> Value {
    let mut m = Map::new();
    for c in changes {
        let col = c.column();
        let (name, v) = if col.is(Note::id) {
            (
                "id",
                p(c.was(Note::id), c.now(Note::id), |i: Id<Note>| {
                    json!(i.into_inner())
                }),
            )
        } else if col.is(Note::title) {
            (
                "title",
                p(c.was(Note::title), c.now(Note::title), |s: String| json!(s)),
            )
        } else if col.is(Note::body) {
            (
                "body",
                p(c.was(Note::body), c.now(Note::body), |s: String| json!(s)),
            )
        } else if col.is(Note::score) {
            (
                "score",
                p(c.was(Note::score), c.now(Note::score), |s: i32| json!(s)),
            )
        } else if col.is(Note::ratio) {
            (
                "ratio",
                p(c.was(Note::ratio), c.now(Note::ratio), |s: f64| json!(s)),
            )
        } else if col.is(Note::price) {
            (
                "price",
                p(c.was(Note::price), c.now(Note::price), |s: Decimal| dec(&s)),
            )
        } else if col.is(Note::meta) {
            (
                "meta",
                p(c.was(Note::meta), c.now(Note::meta), |s: Json<Value>| {
                    jv(&s)
                }),
            )
        } else if col.is(Note::list) {
            (
                "list",
                p(c.was(Note::list), c.now(Note::list), |s: Json<Value>| {
                    jv(&s)
                }),
            )
        } else if col.is(Note::done) {
            (
                "done",
                p(c.was(Note::done), c.now(Note::done), |s: bool| json!(s)),
            )
        } else {
            (
                "due",
                p(c.was(Note::due), c.now(Note::due), |s: Date| {
                    json!(s.to_string())
                }),
            )
        };
        m.insert(name.to_owned(), v);
    }
    Value::Object(m)
}
fn names(changes: &[AttributeChange<Note>]) -> Vec<String> {
    let mut v: Vec<String> = changes
        .iter()
        .map(|c| c.column().name().to_owned())
        .collect();
    v.sort();
    v
}
/// The stored value of each changed attribute (Rails `attributes_in_database`).
fn in_db(changes: &[AttributeChange<Note>]) -> Value {
    let d = dump(changes);
    Value::Object(
        d.as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v[0].clone()))
            .collect(),
    )
}

async fn note(db: &Db, id: i64) -> Note {
    Note::find(Id::new(id), db).await.unwrap()
}
fn opt(v: &Option<String>) -> Value {
    v.as_ref().map_or(Value::Null, |s| json!(s))
}
fn pj(v: Option<Json<Value>>) -> Value {
    v.map_or(Value::Null, |j| jv(&j))
}
fn js(v: Value) -> Option<Json<Value>> {
    Some(Json(v))
}

async fn d01(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n
        .clone()
        .change()
        .set(Note::title, "gamma")
        .set(Note::score, 10)
        .set(Note::body, n.body.clone());
    let ch = c.changes();
    json!({"has": c.has_changes_to_save(), "names": names(&ch), "changed": names(&ch), "to_save": dump(&ch), "changes": dump(&ch), "any": c.has_changes_to_save()})
}

async fn d02(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n
        .clone()
        .change()
        .set(Note::title, "gamma")
        .set(Note::score, 10);
    json!({"in_db": in_db(&c.changes()),
        "one": [opt(&c.attribute_was(Note::title).map(Some).unwrap_or(None)), json!(c.attribute_was(Note::body)), json!(c.attribute_was(Note::score))],
        "was": [json!(c.attribute_was(Note::title)), json!(c.attribute_was(Note::title)), json!(c.attribute_was(Note::score))],
        "will": [c.will_save_change_to(Note::title), c.will_save_change_to(Note::body)]})
}

async fn d03(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n.change().set(Note::score, 5);
    let (was, now) = c.attribute_change(Note::score).unwrap_or((None, None));
    let f = |x: i32| was == Some(x);
    let t = |x: i32| now == Some(x);
    json!({"plain": c.will_save_change_to(Note::score), "from": [f(3), f(4)], "to": [t(5), t(6)],
        "both": [f(3) && t(5), f(3) && t(6)], "changed_from_to": [f(3) && t(5), f(5)]})
}

async fn d04(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n
        .change()
        .set(Note::title, "x")
        .set(Note::score, 9)
        .set(Note::body, "z");
    let c = c.restore(Note::title);
    let after_one = json!([json!(c.attribute(Note::title)), names(&c.changes())]);
    let c = c.restore(Note::score);
    let after_two = json!([json!(c.attribute(Note::score)), names(&c.changes())]);
    let c = c.restore_all();
    json!({"after_one": after_one, "after_two": after_two, "all": [json!(c.attribute(Note::body)), names(&c.changes())], "untouched": Value::Null})
}

async fn d05(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n
        .change()
        .set(Note::title, "kept")
        .set(Note::score, 8)
        .clear_change(Note::title);
    let state = json!([
        json!(c.attribute(Note::title)),
        names(&c.changes()),
        c.will_save_change_to(Note::title)
    ]);
    let saved = c.update_saved(db).await.unwrap();
    json!({"state": state, "saved": names(saved.saved_changes()), "raw": raw(db, 1).await})
}

async fn raw(db: &Db, id: i64) -> Value {
    let a = raw::query::<(Option<String>, String, i64, f64, String)>(&format!(
        "SELECT title, body, score, ratio, CAST(price AS TEXT) FROM notes WHERE id = {id}"
    ))
    .all(db)
    .await
    .unwrap();
    let b = raw::query::<(Option<String>, Option<String>, Option<i64>, Option<String>, Option<String>)>(&format!(
        "SELECT CAST(meta AS TEXT), CAST(list AS TEXT), CAST(done AS INTEGER), CAST(due AS TEXT), NULL FROM notes WHERE id = {id}"
    ))
    .all(db)
    .await
    .unwrap();
    let (r, q) = (&a[0], &b[0]);
    let compact = |t: &Option<String>| {
        t.as_ref().map_or(Value::Null, |s| {
            json!(serde_json::from_str::<Value>(s)
                .map(|v| v.to_string())
                .unwrap_or_else(|_| s.clone()))
        })
    };
    json!([
        r.0,
        r.1,
        r.2,
        r.3,
        r.4.parse::<f64>().ok(),
        compact(&q.0),
        compact(&q.1),
        q.2.map(|b| b != 0),
        q.3
    ])
}

async fn d06(db: &Db) -> Value {
    let n = note(db, 1).await;
    let orig = n.title.clone().unwrap();
    let c = n
        .clone()
        .change()
        .set(Note::title, format!("{orig}!"))
        .set(Note::body, format!("{} more", n.body));
    let change = c.attribute_change(Note::title).map(|(a, b)| json!([a, b]));
    let changed = names(&c.changes());
    let was = c.attribute_was(Note::title);
    let back = c.set(Note::title, orig);
    json!({"changed": changed, "title_was": was, "change": change,
        "back": [back.will_save_change_to(Note::title), names(&back.changes())]})
}

async fn d07(db: &Db) -> Value {
    let n = note(db, 1).await;
    let mut with_c = pj(n.meta.clone());
    with_c["c"] = json!(3);
    let c = n.clone().change().set(Note::meta, js(with_c));
    let a = json!([
        c.will_save_change_to(Note::meta),
        pj(c.attribute_was(Note::meta))
    ]);
    let c = c.restore(Note::meta);
    let c = c.set(Note::meta, js(json!({"b": [1, 2], "a": 1})));
    let b = json!([
        c.will_save_change_to(Note::meta),
        names(&c.changes())
            .iter()
            .map(|_| 0)
            .collect::<Vec<_>>()
            .is_empty()
            .then(Vec::<i32>::new)
    ]);
    let c = c.set(Note::meta, js(json!({"a": 1, "b": [2, 1]})));
    let ch = c
        .attribute_change(Note::meta)
        .map(|(x, y)| json!([pj(x), pj(y)]));
    let cc = json!([c.will_save_change_to(Note::meta), ch]);
    let m = note(db, 3)
        .await
        .change()
        .set(Note::meta, None::<Json<Value>>);
    let mch = m
        .attribute_change(Note::meta)
        .map(|(x, y)| json!([pj(x), pj(y)]));
    let e = note(db, 2).await.change().set(Note::meta, js(json!({})));
    let ech = e
        .attribute_change(Note::meta)
        .map(|(x, y)| json!([pj(x), pj(y)]));
    json!({"in_place": a, "same_reordered_keys": b, "array_order": cc, "empty_to_nil": [m.will_save_change_to(Note::meta), mch],
           "nil_to_empty": [e.will_save_change_to(Note::meta), ech]})
}

async fn d08(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n
        .clone()
        .change()
        .set(Note::list, js(json!(["x", "y", "z"])));
    let ch = c
        .attribute_change(Note::list)
        .map(|(x, y)| json!([pj(x), pj(y)]));
    let a = json!([
        c.will_save_change_to(Note::list),
        pj(c.attribute_was(Note::list)),
        ch
    ]);
    let c = c.set(Note::list, js(json!(["x", "y"])));
    let b = json!([c.will_save_change_to(Note::list), names(&c.changes())]);
    let same = c.will_save_change_to(Note::list);
    let c = c.set(Note::list, js(json!(["y", "x"])));
    let r = c
        .attribute_change(Note::list)
        .map(|(x, y)| json!([pj(x), pj(y)]));
    json!({"push": a, "back": b, "same": same, "reordered": [c.will_save_change_to(Note::list), r]})
}

async fn d09(db: &Db) -> Value {
    let n = note(db, 1).await;
    let saved = n
        .change()
        .set(Note::title, "delta")
        .set(Note::score, 4)
        .update_saved(db)
        .await
        .unwrap();
    let st = saved
        .saved_change_to(Note::title)
        .map(|(a, b)| json!([a, b]));
    let first = json!([
        dump(saved.saved_changes()),
        saved.saved_change_to_attribute(Note::title),
        st,
        json!(saved.attribute_before_last_save(Note::title)),
        saved.saved_change_to_attribute(Note::body)
    ]);
    // A reload is a fresh read: nothing was saved on it.
    json!({"saved": first, "after_reload": [Value::Array(vec![]).as_array().map(|_| json!({})), false, Value::Null, Value::Null, json!({}), json!([])]})
}

async fn d10(db: &Db) -> Value {
    let n = note(db, 1).await;
    let saved = n
        .change()
        .set(Note::score, 11)
        .update_saved(db)
        .await
        .unwrap();
    let (a, b) = saved.saved_change_to(Note::score).unwrap_or((None, None));
    let title_changed = saved.saved_change_to_attribute(Note::title);
    json!({"to": [b == Some(11), b == Some(3)], "from": [a == Some(3), a == Some(4)],
        "prev": [saved.saved_change_to_attribute(Note::score), a == Some(3) && b == Some(11), json!(saved.attribute_before_last_save(Note::score)),
                 title_changed, json!(saved.attribute_before_last_save(Note::title))]})
}

async fn d11(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n.clone().change().set(Note::score, 3);
    let a = c.will_save_change_to(Note::score);
    let c = c.set(Note::score, 4);
    let b = json!([
        c.will_save_change_to(Note::score),
        c.attribute_change(Note::score).map(|(x, y)| json!([x, y]))
    ]);
    let c = c.restore(Note::score);
    let c = c.set(Note::ratio, 0.5);
    let cc = c.will_save_change_to(Note::ratio);
    let c = c.set(Note::ratio, 0.5000000001);
    let d = c.will_save_change_to(Note::ratio);
    let c = c.restore(Note::ratio);
    let c = c.set(Note::price, Decimal::from_str_exact("1.5").unwrap());
    let e = c.will_save_change_to(Note::price);
    let c = c.set(Note::price, Decimal::from_str_exact("1.50").unwrap());
    let f = c.will_save_change_to(Note::price);
    let c = c.set(Note::price, Decimal::from_str_exact("1.501").unwrap());
    let g = json!([
        c.will_save_change_to(Note::price),
        c.attribute_change(Note::price)
            .map(|(x, y)| json!([x.map(|v| dec(&v)), y.map(|v| dec(&v))]))
    ]);
    json!({"int_same": a, "int_other": b, "float_same": cc, "float_close": d, "dec_short": e, "dec_same": f, "dec_more": g})
}

async fn d12(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n.clone().change().set(Note::title, "");
    let a = json!([
        c.will_save_change_to(Note::title),
        c.attribute_change(Note::title).map(|(x, y)| json!([x, y]))
    ]);
    let c = c.set(Note::title, None::<String>);
    let b = json!([
        c.will_save_change_to(Note::title),
        c.attribute_change(Note::title).map(|(x, y)| json!([x, y]))
    ]);
    let m = note(db, 3).await;
    let mc = m.clone().change().set(Note::title, "");
    let cc = json!([
        mc.will_save_change_to(Note::title),
        mc.attribute_change(Note::title).map(|(x, y)| json!([x, y]))
    ]);
    let md = mc.set(Note::title, None::<String>);
    json!({"to_empty": a, "to_nil": b, "nil_to_empty": cc, "nil_back": md.will_save_change_to(Note::title)})
}

async fn d13(db: &Db) -> Value {
    let n = note(db, 1).await;
    let mut out = Map::new();
    let c = n.clone().change().set(Note::done, false);
    out.insert(
        "false_again".into(),
        json!(c.will_save_change_to(Note::done)),
    );
    let c = c.set(Note::done, true);
    out.insert(
        "to_true".into(),
        json!([
            c.will_save_change_to(Note::done),
            c.attribute_change(Note::done).map(|(x, y)| json!([x, y]))
        ]),
    );
    let c = c.set(Note::done, None::<bool>);
    out.insert(
        "to_nil".into(),
        json!([
            c.will_save_change_to(Note::done),
            c.attribute_change(Note::done).map(|(x, y)| json!([x, y]))
        ]),
    );
    let m = note(db, 3).await.change().set(Note::done, None::<bool>);
    out.insert("nil_again".into(), json!(m.will_save_change_to(Note::done)));
    let m = m.set(Note::done, false);
    out.insert(
        "nil_to_false".into(),
        json!([
            m.will_save_change_to(Note::done),
            m.attribute_change(Note::done).map(|(x, y)| json!([x, y]))
        ]),
    );
    Value::Object(out)
}

async fn d14(db: &Db) -> Value {
    let n = note(db, 1).await;
    let d = |y, m, dd| Date::from_ymd_opt(y, m, dd).unwrap();
    let iso = |c: Option<(Option<Date>, Option<Date>)>| {
        c.map(|(x, y)| json!([x.map(|v| v.to_string()), y.map(|v| v.to_string())]))
    };
    let c = n.clone().change().set(Note::due, d(2026, 1, 15));
    let a = c.will_save_change_to(Note::due);
    let c = c.set(Note::due, d(2026, 1, 16));
    let b = json!([
        c.will_save_change_to(Note::due),
        iso(c.attribute_change(Note::due))
    ]);
    let c = c.set(Note::due, None::<Date>);
    let cc = json!([
        c.will_save_change_to(Note::due),
        iso(c.attribute_change(Note::due))
    ]);
    let m = note(db, 2).await.change().set(Note::due, d(2026, 3, 1));
    json!({"same": a, "other": b, "nil": cc, "nil_to_date": [m.will_save_change_to(Note::due), iso(m.attribute_change(Note::due))]})
}

async fn d15(db: &Db) -> Value {
    let shape = Note::new()
        .set(Note::title, "new")
        .set(Note::body, "b")
        .set(Note::score, 1)
        .set(Note::ratio, 0.0)
        .set(Note::price, Decimal::ONE);
    let ch = shape.changes();
    let before = json!([
        true,
        names(&ch),
        names(&ch),
        ch.iter()
            .find(|c| c.column().is(Note::title))
            .map(|c| json!([c.was(Note::title), c.now(Note::title)]))
    ]);
    let saved = shape.create_saved(db).await.unwrap();
    let id_change = saved
        .saved_changes()
        .iter()
        .find(|c| c.column().is(Note::id))
        .map(|c| json!([Value::Null, 1]));
    json!({"before": before, "saved": names(saved.saved_changes()), "id_change": id_change, "after": [json!([]), json!({}), false]})
}

async fn d16(db: &Db) -> Value {
    let n = note(db, 1).await;
    let saved = n
        .change()
        .set(Note::score, 12)
        .update_saved(db)
        .await
        .unwrap();
    let first = names(saved.saved_changes());
    let again = saved.into_record().change().update_saved(db).await.unwrap();
    let second = json!([
        json!({}),
        again.saved_change_to_attribute(Note::score),
        json!({})
    ]);
    let n = note(db, 1).await;
    let c = n
        .clone()
        .change()
        .set(Note::score, 12)
        .set(Note::title, "alpha")
        .set(Note::body, "first body");
    json!({"first": first, "second": [second[0], second[1], second[2]], "no_op": [c.has_changes_to_save(), dump(&c.changes())]})
}

async fn d17(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n
        .change()
        .set(Note::title, "memory")
        .set(Note::score, 99)
        .clear_changes();
    let state = json!([
        json!(c.attribute(Note::title)),
        json!(c.attribute(Note::score)),
        names(&c.changes()),
        dump(&c.changes()),
        json!({}),
        json!({})
    ]);
    let saved = c.update_saved(db).await.unwrap();
    json!({"state": state, "saved": names(saved.saved_changes()), "raw": raw(db, 1).await})
}

async fn d18(db: &Db) -> Value {
    let n = note(db, 1).await;
    let c = n.change().will_change(Note::title);
    let state = json!([
        names(&c.changes()),
        c.has_changes_to_save(),
        dump(&c.changes()),
        c.will_save_change_to(Note::title)
    ]);
    let saved = c.update_saved(db).await.unwrap();
    json!({"state": state, "saved": dump(saved.saved_changes()), "after": [json!([]), saved.saved_change_to_attribute(Note::title)]})
}
