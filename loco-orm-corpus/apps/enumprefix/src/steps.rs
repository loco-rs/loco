//! Enumprefix steps P01..P16 (D2801): what Rails' generated names (`level_high`, `paid_tier`, `phase_late`, `silver_medal`,
//! `blue_tag`) select and answer, as the typed column forms; shared labels, a label that is not its stored text, the array
//! form, `default:`, `validate:` and `scopes: false`.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::{ErrorKind, ValidationErrors};
use loco_orm::expr::count;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Gadget, Grade, Lane, Level, Opt, Stage, Strictv, Sw, Tag, Tier, Vis};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "P01" => p01, "P02" => p02, "P03" => p03, "P04" => p04, "P05" => p05, "P06" => p06, "P07" => p07, "P08" => p08,
    "P09" => p09, "P10" => p10, "P11" => p11, "P12" => p12, "P13" => p13, "P14" => p14, "P15" => p15, "P16" => p16,
}

fn lab<E: EnumLabels>(v: &Option<E>) -> Value {
    v.as_ref().map_or(Value::Null, |e| json!(e.label()))
}
fn s<E: EnumLabels>(v: &Option<E>) -> String {
    v.as_ref().map_or(String::new(), |e| e.label().to_owned())
}
async fn names(db: &Db, q: Query<Gadget>) -> Value {
    json!(q
        .order(Gadget::id)
        .select(Gadget::name)
        .all(db)
        .await
        .unwrap())
}
async fn by_id(db: &Db, id: i64) -> Gadget {
    Gadget::find(Id::new(id), db).await.unwrap()
}
async fn raw2(db: &Db, sql: &str) -> Value {
    let rows = raw::query::<(String, Option<String>)>(sql)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>())
}
async fn raw_ints(db: &Db, sql: &str, n: usize) -> Value {
    // Every column cast to text so each reads as one type; NULL stays null.
    let rows = raw::query::<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )>(sql)
    .all(db)
    .await
    .unwrap();
    json!(rows
        .iter()
        .map(|r| {
            let all = [&r.0, &r.1, &r.2, &r.3, &r.4];
            json!(all
                .iter()
                .take(n)
                .map(|v| v.as_ref().and_then(|t| t
                    .parse::<i64>()
                    .ok()
                    .map(Value::from)
                    .or_else(|| Some(json!(t)))))
                .collect::<Vec<_>>())
        })
        .collect::<Vec<_>>())
}
fn invalid_enum() -> Value {
    json!({"error": "invalid_enum"})
}

async fn p01(db: &Db) -> Value {
    let g = by_id(db, 2).await;
    let e = by_id(db, 5).await;
    let is = |g: &Gadget, v: Level| g.level == Some(v);
    json!({
        "high": names(db, Gadget::filter(Gadget::level.eq(Level::High))).await,
        "low": names(db, Gadget::filter(Gadget::level.eq(Level::Low))).await,
        "not_high": names(db, Gadget::filter(Gadget::level.ne(Level::High))).await,
        "not_low": names(db, Gadget::filter(Gadget::level.ne(Level::Low))).await,
        "preds": [is(&g, Level::High), is(&g, Level::Low)],
        "eps": [is(&e, Level::High), is(&e, Level::Low)],
        "chain": names(db, Gadget::filter(Gadget::level.eq(Level::High) & Gadget::lane.eq(Lane::Low))).await,
        "count": Gadget::filter(Gadget::level.eq(Level::High)).count(db).await.unwrap(),
    })
}

async fn p02(db: &Db) -> Value {
    let g = by_id(db, 2).await;
    json!({
        "paid": names(db, Gadget::filter(Gadget::tier.eq(Tier::Paid))).await,
        "free": names(db, Gadget::filter(Gadget::tier.eq(Tier::Free))).await,
        "not_paid": names(db, Gadget::filter(Gadget::tier.ne(Tier::Paid))).await,
        "preds": [g.tier == Some(Tier::Paid), g.tier == Some(Tier::Free)],
        "chain": names(db, Gadget::filter(Gadget::tier.eq(Tier::Paid) & Gadget::level.eq(Level::High))).await,
    })
}

async fn p03(db: &Db) -> Value {
    let g = by_id(db, 4).await;
    json!({
        "late": names(db, Gadget::filter(Gadget::stage.eq(Stage::Late))).await,
        "early": names(db, Gadget::filter(Gadget::stage.eq(Stage::Early))).await,
        "not_late": names(db, Gadget::filter(Gadget::stage.ne(Stage::Late))).await,
        "silver": names(db, Gadget::filter(Gadget::grade.eq(Grade::Silver))).await,
        "gold": names(db, Gadget::filter(Gadget::grade.eq(Grade::Gold))).await,
        "not_gold": names(db, Gadget::filter(Gadget::grade.ne(Grade::Gold))).await,
        "preds": [g.stage == Some(Stage::Late), g.stage == Some(Stage::Early), g.grade == Some(Grade::Silver), g.grade == Some(Grade::Gold)],
    })
}

async fn p04(db: &Db) -> Value {
    let g = by_id(db, 1).await;
    // `level_high!` and the others: assign, then save.
    let saved = g
        .change()
        .set(Gadget::level, Some(Level::High))
        .set(Gadget::tier, Some(Tier::Paid))
        .set(Gadget::stage, Some(Stage::Late))
        .set(Gadget::grade, Some(Grade::Silver))
        .set(Gadget::tag, Some(Tag::Blue))
        .update(db)
        .await
        .is_ok();
    let g = by_id(db, 1).await;
    json!({
        "returns": [saved, saved, saved, saved, saved],
        "now": [lab(&g.level), lab(&g.tier), lab(&g.stage), lab(&g.grade), lab(&g.tag)],
        "raw": raw_tag(db, "SELECT CAST(level AS TEXT), CAST(tier AS TEXT), CAST(stage AS TEXT), CAST(grade AS TEXT), tag FROM gadgets WHERE id = 1").await,
    })
}
async fn raw_tag(db: &Db, sql: &str) -> Value {
    raw_ints(db, sql, 5).await
}

async fn p05(db: &Db) -> Value {
    let g = by_id(db, 3).await;
    let before = json!([lab(&g.level), lab(&g.lane)]);
    g.change()
        .set(Gadget::lane, Some(Lane::Low))
        .update(db)
        .await
        .unwrap();
    let g = by_id(db, 3).await;
    json!({
        "before": before,
        "after": [lab(&g.level), lab(&g.lane)],
        "low_levels": names(db, Gadget::filter(Gadget::level.eq(Level::Low))).await,
        "low_lanes": names(db, Gadget::filter(Gadget::lane.eq(Lane::Low))).await,
        "both": names(db, Gadget::filter(Gadget::level.eq(Level::Low) & Gadget::lane.eq(Lane::Low))).await,
        "either": names(db, Gadget::filter(Gadget::level.eq(Level::Low) | Gadget::lane.eq(Lane::Low))).await,
    })
}

async fn p06(db: &Db) -> Value {
    let map = |_: ()| -> Value {
        Tag::LABELS
            .iter()
            .map(|l| {
                (
                    (*l).to_owned(),
                    json!(Tag::from_label(l).map(|t| loco_orm::types::DbEnum::as_db(&t))),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    let out = json!({
        "red": names(db, Gadget::filter(Gadget::tag.eq(Tag::Red))).await,
        "blue": names(db, Gadget::filter(Gadget::tag.eq(Tag::Blue))).await,
        "not_red": names(db, Gadget::filter(Gadget::tag.ne(Tag::Red))).await,
        "where": names(db, Gadget::filter(Gadget::tag.eq(Tag::Red))).await,
        "where_text": names(db, Gadget::filter(Gadget::tag.eq(Tag::from_label("red").unwrap()))).await,
        "raw_text": names(db, Gadget::filter(Gadget::tag.eq(Tag::Red))).await,
        "map": map(()),
        "raw": raw2(db, "SELECT name, tag FROM gadgets ORDER BY id").await,
    });
    Gadget::filter(Gadget::tag.eq(Tag::Red))
        .change()
        .set(Gadget::tag, Some(Tag::Blue))
        .update_all(db)
        .await
        .unwrap();
    let mut out = out;
    out["after"] = raw2(db, "SELECT name, tag FROM gadgets ORDER BY id").await;
    out
}

async fn p07(db: &Db) -> Value {
    let n = Gadget::new()
        .set(Gadget::name, "p07")
        .create(db)
        .await
        .unwrap();
    json!({
        "map": Sw::LABELS.iter().map(|l| ((*l).to_owned(), json!(Sw::from_label(l).map(|v| v as i64)))).collect::<serde_json::Map<_, _>>(),
        "default": n.sw.label(),
        "raw": raw_ints(db, "SELECT CAST(sw AS TEXT), NULL, NULL, NULL, NULL FROM gadgets WHERE name = 'p07'", 1).await,
        "on": names(db, Gadget::filter(Gadget::sw.eq(Sw::On))).await,
        "off": names(db, Gadget::filter(Gadget::sw.eq(Sw::Off))).await,
        "new": [Sw::Off.label(), Sw::On.label(), Sw::from_int(1).unwrap().label()],
    })
}

async fn p08(db: &Db) -> Value {
    let a = Gadget::new()
        .set(Gadget::name, "p08a")
        .create(db)
        .await
        .unwrap();
    let b = Gadget::new()
        .set(Gadget::name, "p08b")
        .set(Gadget::strictv, Strictv::Y)
        .set(Gadget::level, Some(Level::High))
        .create(db)
        .await
        .unwrap();
    json!({
        "a": [a.strictv.label(), a.sw.label(), lab(&a.level), lab(&a.opt)],
        "b": [b.strictv.label(), lab(&b.level)],
        "raw": raw_ints(db, "SELECT name, CAST(level AS TEXT), CAST(strictv AS TEXT), CAST(sw AS TEXT), NULL FROM gadgets WHERE name LIKE 'p08%' ORDER BY id", 4).await,
    })
}

async fn p09(db: &Db) -> Value {
    // An unknown label or integer never becomes a value: `from_label` / `from_int` answer `None`, which is the error
    // `validate: true` files on the attribute. Nothing is written.
    let attempt = |input: Option<Strictv>| -> (bool, Vec<String>, Vec<String>) {
        let mut e = ValidationErrors::new();
        if input.is_none() {
            e.add_kind(Gadget::strictv, ErrorKind::Inclusion);
        }
        (
            e.is_empty(),
            e.full_messages(),
            e.details().map(|(_, k, _)| k.code().to_owned()).collect(),
        )
    };
    let a = attempt(Strictv::from_label("bogus"));
    let b = attempt(Strictv::from_int(7));
    let c = attempt(Strictv::from_label("z"));
    let saved = if a.0 {
        Gadget::new()
            .set(Gadget::name, "p09a")
            .set(Gadget::strictv, Strictv::X)
            .create(db)
            .await
            .is_ok()
    } else {
        false
    };
    let count = Gadget::filter(Gadget::name.like("p09%"))
        .count(db)
        .await
        .unwrap();
    json!({"a": [a.0, a.1, a.2, saved], "b": [b.0, b.1], "c": [c.0, "z"], "saved": count})
}

async fn p10(_db: &Db) -> Value {
    let check = |input: Option<&str>| -> (bool, Vec<String>) {
        let mut e = ValidationErrors::new();
        if let Some(t) = input {
            if Opt::from_label(t).is_none() {
                e.add_kind(Gadget::opt, ErrorKind::Inclusion);
            }
        }
        (e.is_empty(), e.full_messages())
    };
    let n = check(None);
    let b = check(Some("zzz"));
    let g = check(Some("b"));
    json!({"nil": [n.0, n.1], "bad": [b.0, b.1], "good": [g.0, Opt::from_label("b").map(|o| o.label())]})
}

async fn p11(db: &Db) -> Value {
    json!({
        "raised": [
            if Level::from_label("bogus").is_none() { invalid_enum() } else { Value::Null },
            if Level::from_int(9).is_none() { invalid_enum() } else { Value::Null },
            if Tag::from_label("nope").is_none() { invalid_enum() } else { Value::Null },
            if Sw::from_label("maybe").is_none() { invalid_enum() } else { Value::Null },
        ],
        "vis_where": names(db, Gadget::filter(Gadget::vis.eq(Vis::Priv))).await,
        "vis_not": names(db, Gadget::filter(Gadget::vis.ne(Vis::Priv))).await,
        "vis_set": Vis::from_label("priv").map(|v| v.label()),
        "map": Vis::LABELS.iter().map(|l| ((*l).to_owned(), json!(Vis::from_label(l).map(|v| v as i64)))).collect::<serde_json::Map<_, _>>(),
    })
}

async fn p12(db: &Db) -> Value {
    let grouped: Vec<(Option<Level>, i64)> = Gadget::query()
        .group(Gadget::level)
        .select((Gadget::level, count()))
        .all(db)
        .await
        .unwrap();
    let mut g: Vec<(String, i64)> = grouped.into_iter().map(|(k, n)| (s(&k), n)).collect();
    g.sort();
    let two: Vec<(Option<Level>, Option<Tier>, i64)> = Gadget::query()
        .group((Gadget::level, Gadget::tier))
        .select((Gadget::level, Gadget::tier, count()))
        .all(db)
        .await
        .unwrap();
    let mut two: Vec<Value> = two
        .into_iter()
        .map(|(a, b, n)| json!([[s(&a), s(&b)], n]))
        .collect();
    two.sort_by_key(ToString::to_string);
    let pairs: Vec<(Option<Level>, Option<Stage>)> = Gadget::query()
        .order(Gadget::id)
        .select((Gadget::level, Gadget::stage))
        .all(db)
        .await
        .unwrap();
    json!({
        "chain": names(db, Gadget::filter(Gadget::level.eq(Level::High) & Gadget::tier.eq(Tier::Paid) & Gadget::stage.eq(Stage::Late))).await,
        "none": names(db, Gadget::filter(Gadget::level.eq(Level::Low) & Gadget::tier.eq(Tier::Paid) & Gadget::stage.eq(Stage::Late) & Gadget::grade.eq(Grade::Silver))).await,
        "group": g.into_iter().map(|(k, n)| (k, json!(n))).collect::<serde_json::Map<_, _>>(),
        "group_two": two,
        "not_chain": names(db, Gadget::filter(Gadget::level.ne(Level::Low) & Gadget::lane.ne(Lane::Low))).await,
        "pluck": pairs.iter().map(|(a, b)| json!([lab(a), lab(b)])).collect::<Vec<_>>(),
        "exists": [Gadget::filter(Gadget::level.eq(Level::High)).exists(db).await.unwrap(),
                   Gadget::filter(Gadget::level.eq(Level::High) & Gadget::lane.eq(Lane::Low)).exists(db).await.unwrap()],
    })
}

async fn p13(db: &Db) -> Value {
    json!({
        "sym": names(db, Gadget::filter(Gadget::level.eq(Level::High))).await,
        "str": names(db, Gadget::filter(Gadget::level.eq(Level::from_label("high").unwrap()))).await,
        "int": names(db, Gadget::filter(Gadget::level.eq(Level::from_int(1).unwrap()))).await,
        "arr": names(db, Gadget::filter(Gadget::level.eq(Level::Low) | Gadget::level.eq(Level::High))).await,
        "arr_nil": names(db, Gadget::filter(Gadget::level.eq(Level::Low) | Gadget::level.is_null())).await,
        "nil": names(db, Gadget::filter(Gadget::level.is_null())).await,
        "not": names(db, Gadget::filter(Gadget::level.ne(Level::High))).await,
        "not_nil": names(db, Gadget::filter(Gadget::level.is_not_null())).await,
        "two": names(db, Gadget::filter(Gadget::level.eq(Level::High) & Gadget::lane.eq(Lane::Low))).await,
        "rev": names(db, Gadget::filter(Gadget::tag.ne(Tag::Red))).await,
    })
}

async fn p14(db: &Db) -> Value {
    let g = by_id(db, 1).await;
    let c = g.clone().change().set(Gadget::level, Some(Level::High));
    let now = c.attribute(Gadget::level);
    let mem = json!([
        now == Some(Level::High),
        now == Some(Level::Low),
        c.has_changes_to_save(),
        lab(&c.attribute_was(Gadget::level)),
        c.attribute_change(Gadget::level)
            .map(|(a, b)| json!([lab(&a), lab(&b)]))
    ]);
    let c2 = c.set(Gadget::stage, Stage::from_label("late"));
    let mut changed: Vec<String> = c2.changed().iter().map(|x| x.name().to_owned()).collect();
    changed.sort();
    let stage = c2.attribute(Gadget::stage);
    let mem2 = json!([
        stage == Some(Stage::Late),
        stage == Some(Stage::Early),
        changed
    ]);
    let g = by_id(db, 1).await;
    json!({"mem": mem, "mem2": mem2, "reloaded": [lab(&g.level), lab(&g.stage), []]})
}

async fn p15(db: &Db) -> Value {
    let high = || Gadget::filter(Gadget::level.eq(Level::High));
    let a = high().build(Gadget::new().set(Gadget::name, "p15a"));
    let b = Gadget::filter(Gadget::level.eq(Level::High) & Gadget::tier.eq(Tier::Paid))
        .create(Gadget::new().set(Gadget::name, "p15b"), db)
        .await
        .unwrap();
    let c = Gadget::filter(Gadget::level.ne(Level::High))
        .build(Gadget::new().set(Gadget::name, "p15c"));
    json!({
        "a": [lab(&a.get(Gadget::level)), true],
        "b": [lab(&b.level), lab(&b.tier), true],
        "c": lab(&c.get(Gadget::level)),
        "raw": raw_ints(db, "SELECT name, CAST(level AS TEXT), CAST(tier AS TEXT), NULL, NULL FROM gadgets WHERE name LIKE 'p15%' ORDER BY id", 3).await,
    })
}

async fn p16(db: &Db) -> Value {
    let g = by_id(db, 2).await;
    let mut out = serde_json::Map::new();
    let g = g
        .change()
        .set(Gadget::level, Level::from_label("low"))
        .update(db)
        .await
        .unwrap();
    out.insert("sym".into(), lab(&g.level));
    let g = g
        .change()
        .set(Gadget::level, Level::from_label("high"))
        .update(db)
        .await
        .unwrap();
    out.insert("str".into(), lab(&g.level));
    let g = g
        .change()
        .set(Gadget::level, Level::from_int(0))
        .update(db)
        .await
        .unwrap();
    out.insert("int".into(), lab(&g.level));
    let c = g.clone().change().set(Gadget::level, Some(Level::Low));
    out.insert(
        "noop".into(),
        json!([
            c.has_changes_to_save(),
            c.will_save_change_to(Gadget::level)
        ]),
    );
    out.insert(
        "raw".into(),
        raw_ints(
            db,
            "SELECT CAST(level AS TEXT), NULL, NULL, NULL, NULL FROM gadgets WHERE id = 2",
            1,
        )
        .await,
    );
    Value::Object(out)
}
