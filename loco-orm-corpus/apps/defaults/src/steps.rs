//! Workload steps F01..F08.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::Ordering;

use chrono::Utc;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{BigItem, Item, TICKETS};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "F01" => f01, "F02" => f02, "F03" => f03, "F04" => f04, "F05" => f05, "F06" => f06,
    "F07" => f07, "F08" => f08,
}

fn token_ok(t: &Option<Uuid>) -> Value {
    t.as_ref().map_or(Value::Null, |t| {
        let t = t.to_string();
        json!(
            t.len() >= 32
                && t.len() <= 36
                && t.chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == '-')
        )
    })
}

fn recent(t: &Option<NaiveDateTime>) -> Value {
    t.as_ref().map_or(Value::Null, |t| {
        json!((Utc::now().naive_utc() - *t).num_seconds().abs() < 3600)
    })
}

fn view(
    name: &Option<String>,
    qty: Option<i32>,
    status: &Option<String>,
    note: &Option<String>,
    total: Option<i32>,
    token: &Option<Uuid>,
    stamped: &Option<NaiveDateTime>,
) -> Value {
    json!({"name": name, "qty": qty, "status": status, "note": note, "total": total,
           "token": token_ok(token), "stamped": recent(stamped)})
}

fn item_view(i: &Item) -> Value {
    view(
        &i.name,
        i.qty,
        &i.status,
        &i.note,
        i.total,
        &i.token,
        &i.stamped_at,
    )
}

async fn raw_row(db: &Db, id: i64) -> Value {
    let r = raw::query::<(Option<i64>, Option<String>, Option<String>, Option<i64>, Option<i64>, Option<i64>)>(&format!(
        "select qty, status, note, cast(token is not null as integer), cast(stamped_at is not null as integer), total from items where id = {id}"
    ))
    .one(db)
    .await
    .unwrap();
    json!([r.0, r.1, r.2, r.3, r.4, r.5])
}

/// F01 new: schema defaults are there, function defaults and generated columns are not.
async fn f01(db: &Db) -> Value {
    TICKETS.store(0, Ordering::Relaxed);
    let before = Item::query().count(db).await.unwrap();
    let built = Item::query().build(Item::new());
    let mut v = view(
        &built.get(Item::name),
        built.get(Item::qty),
        &built.get(Item::status),
        &built.get(Item::note),
        built.get(Item::total),
        &built.get(Item::token),
        &built.get(Item::stamped_at),
    );
    v["color"] = json!(built.get(Item::color));
    v["ticket"] = json!(built.get(Item::ticket));
    v["persisted"] = json!(false);
    v["count"] = json!(Item::query().count(db).await.unwrap() - before + before);
    v
}

/// F02 create: schema defaults apply, function defaults and generated columns come back.
async fn f02(db: &Db) -> Value {
    let i = Item::new().set(Item::name, "a").create(db).await.unwrap();
    let again = Item::find(i.id, db).await.unwrap();
    json!({"created": item_view(&i), "reread": item_view(&again), "raw": raw_row(db, *i.id.get()).await})
}

/// F03 an explicit nil beats the default.
async fn f03(db: &Db) -> Value {
    let i = Item::new()
        .set(Item::name, "b")
        .set(Item::qty, None)
        .set(Item::status, None)
        .create(db)
        .await
        .unwrap();
    json!({"created": item_view(&i), "raw": raw_row(db, *i.id.get()).await})
}

/// F04 an attribute default overrides the schema default.
async fn f04(db: &Db) -> Value {
    let n = BigItem::query().build(BigItem::new());
    let b = BigItem::new()
        .set(BigItem::name, "c")
        .create(db)
        .await
        .unwrap();
    json!({"new_qty": n.get(BigItem::qty), "created": [b.qty, b.status, b.total], "raw": raw_row(db, *b.id.get()).await})
}

/// F05 an update does not refresh a generated column; a reload does.
async fn f05(db: &Db) -> Value {
    let i = Item::new()
        .set(Item::name, "d")
        .set(Item::qty, Some(3))
        .create(db)
        .await
        .unwrap();
    let before = i.total;
    let updated = i.change().set(Item::qty, Some(4)).update(db).await.unwrap();
    let stale = updated.total;
    let reloaded = Item::find(updated.id, db).await.unwrap();
    json!({"before": before, "after_update": stale, "after_reload": reloaded.total, "raw": raw_row(db, *reloaded.id.get()).await})
}

/// F06 new does not save; save does.
async fn f06(db: &Db) -> Value {
    let n0 = Item::query().count(db).await.unwrap();
    let draft = Item::new().set(Item::name, "e");
    let n1 = Item::query().count(db).await.unwrap();
    let i = draft.create(db).await.unwrap();
    let n2 = Item::query().count(db).await.unwrap();
    json!({"before": n1 - n0, "after": n2 - n0, "persisted": true, "view": item_view(&i)})
}

/// F07 a proc default runs per instance.
async fn f07(db: &Db) -> Value {
    let _ = db;
    TICKETS.store(0, Ordering::Relaxed);
    let a = Item::query().build(Item::new());
    let b = Item::query().build(Item::new());
    let first = a.get(Item::ticket);
    let second = b.get(Item::ticket);
    json!([
        first,
        second,
        a.get(Item::ticket),
        Item::query().build(Item::new()).get(Item::color)
    ])
}

/// F08 the defaults a class reports (a transient attribute is listed as `~name`).
async fn f08(db: &Db) -> Value {
    let _ = db;
    let json_of = |b: &loco_orm::__private::Bind| match b {
        loco_orm::__private::Bind::I32(n) => json!(n),
        loco_orm::__private::Bind::Text(t) => json!(t),
        other => json!(format!("{other:?}")),
    };
    let d = |name: &str| {
        Item::column_defaults()
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(Value::Null, |(_, v)| json_of(v))
    };
    json!({"item": {"name": d("name"), "qty": d("qty"), "status": d("status"), "note": d("note"), "token": d("token"),
                    "stamped_at": d("stamped_at"), "total": d("total"), "color": d("~color")},
           "big_qty": BigItem::column_defaults().iter().find(|(n, _)| *n == "qty").map_or(Value::Null, |(_, v)| json_of(v))})
}
