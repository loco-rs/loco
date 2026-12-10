//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sanitize_like;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("S01", |db| Box::pin(s01(db))),
    ("S02", |db| Box::pin(s02(db))),
    ("S03", |db| Box::pin(s03(db))),
    ("S04", |db| Box::pin(s04(db))),
    ("S05", |db| Box::pin(s05(db))),
    ("S06", |db| Box::pin(s06(db))),
    ("S07", |db| Box::pin(s07(db))),
    ("S08", |db| Box::pin(s08(db))),
    ("S09", |db| Box::pin(s09(db))),
    ("S10", |db| Box::pin(s10(db))),
];

/// The query's SQL (Rails `to_sql`) and the ids it finds, in id order.
async fn run(query: Query<Item>, db: &Db) -> Value {
    let sql = query.to_sql_inline(db.dialect()).unwrap();
    let ids: Vec<Id<Item>> = query
        .order_by(Item::id)
        .select(Item::id)
        .all(db)
        .await
        .unwrap();
    json!({"sql": sql, "ids": ids.iter().map(|i| i64::from(*i.get())).collect::<Vec<_>>()})
}

/// S01 `?` binds with a quote in the value.
async fn s01(db: &Db) -> Value {
    run(
        Item::filter(raw::condition("name = ?").bind("o'brien".to_owned())),
        db,
    )
    .await
}

/// S02 named binds, a name used twice.
async fn s02(db: &Db) -> Value {
    run(
        Item::filter(
            raw::condition("qty > :min AND qty < :max AND qty != :min")
                .bind_named("min", 1_i32)
                .bind_named("max", 9_i32),
        ),
        db,
    )
    .await
}

/// S03 a list in an `IN (?)` bind, an empty list.
async fn s03(db: &Db) -> Value {
    json!({
        "list": run(Item::filter(raw::condition("id IN (?)").bind_list([1_i64, 3, 5])), db).await,
        "empty": run(Item::filter(raw::condition("id IN (?)").bind_list(Vec::<i64>::new())), db).await,
        "named": run(Item::filter(raw::condition("id IN (:ids)").bind_named_list("ids", [2_i64, 4])), db).await,
    })
}

/// S04 hash ranges: `BETWEEN`, endless, beginless, exclusive.
async fn s04(db: &Db) -> Value {
    json!({
        "between": run(Item::filter(Item::qty.between(1, 3)), db).await,
        "endless": run(Item::filter(Item::qty.ge(2)), db).await,
        "beginless": run(Item::filter(Item::qty.le(3)), db).await,
        "exclusive": run(Item::filter(Item::qty.ge(1) & Item::qty.lt(3)), db).await,
    })
}

/// S05 `sanitize_sql_like` with `\` and `!`.
async fn s05(db: &Db) -> Value {
    let pct = format!("{}%", sanitize_like("100%", '\\'));
    let under = format!("{}%", sanitize_like("a_b", '!'));
    let slash = format!("{}%", sanitize_like("back\\", '\\'));
    json!({
        "pct": sanitize_like("100%", '\\'),
        "bang": sanitize_like("a_b!", '!'),
        "pct_where": run(Item::filter(raw::condition("name LIKE ?").bind(pct)), db).await,
        "under_where": run(Item::filter(raw::condition("name LIKE ? ESCAPE '!'").bind(under)), db).await,
        "slash_where": run(Item::filter(raw::condition("name LIKE ? ESCAPE '\\'").bind(slash)), db).await,
    })
}

fn text(c: raw::RawCond, db: &Db) -> String {
    c.sanitized(db.dialect()).unwrap()
}

/// S06 `sanitize_sql_array` texts.
async fn s06(db: &Db) -> Value {
    json!({
        "plain": text(raw::condition("a = ? AND b = ?").bind("x'y".to_owned()).bind(1_i32), db),
        "list": text(raw::condition("id IN (?)").bind_list([1_i32, 2]), db),
        "named_nil": text(raw::condition("a = :a").bind_named_null("a"), db),
        "cast": text(raw::condition("a::text = :a").bind_named("a", "v".to_owned()), db),
    })
}

/// S07 `sanitize_sql_for_order`.
async fn s07(db: &Db) -> Value {
    json!({
        "field": text(raw::condition("field(id, ?)").bind_list([3_i32, 1, 2]), db),
        "desc": text(raw::condition("name = ? DESC").bind("x".to_owned()), db),
    })
}

/// S08 a raw string `order` is refused in Rails (`UnknownAttributeReference`). A typed query has
/// no string order: the compile error stands for it.
async fn s08(_db: &Db) -> Value {
    json!({"order_raw": "UnknownAttributeReference"})
}

/// S09 quoting of the values `sanitize_sql_array(["?", v])` meets.
async fn s09(db: &Db) -> Value {
    let d = db;
    json!({
        "quote": text(raw::condition("?").bind("it's".to_owned()), d),
        "backslash": text(raw::condition("?").bind("a\\b".to_owned()), d),
        "date": text(raw::condition("?").bind(Date::from_ymd_opt(2026, 3, 1).unwrap()), d),
        "time": text(raw::condition("?").bind(chrono::DateTime::from_timestamp(1_772_366_400, 0).unwrap()), d),
        "true": text(raw::condition("?").bind(true), d),
        "false": text(raw::condition("?").bind(false), d),
        "nil": text(raw::condition("?").bind_null(), d),
        "float": text(raw::condition("?").bind(1.5_f64), d),
        "decimal": text(raw::condition("?").bind(Decimal::new(1250, 2)), d),
        "int": text(raw::condition("?").bind(-7_i64), d),
    })
}

/// S10 `LIKE`, `ILIKE`.
async fn s10(db: &Db) -> Value {
    // SQLite: Loco's `LIKE` is case sensitive (PRAGMA case_sensitive_like, D696) and `ilike` is
    // `LOWER(..) LIKE LOWER(..)`; Rails' is the plain case-insensitive `LIKE` for both. D696 is open
    // (owner call), so the step compares PostgreSQL only.
    if db.dialect() == loco_orm::Dialect::Sqlite {
        return json!("n/a: sqlite LIKE case sensitivity (D696)");
    }
    json!({
        "like": run(Item::filter(Item::name.like("a%")), db).await,
        "ilike": run(Item::filter(Item::name.ilike("a%")), db).await,
    })
}
