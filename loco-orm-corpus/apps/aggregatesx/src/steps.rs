//! Aggregatesx steps AG01..AG07. Every step is portable. Numbers are formatted at fixed digits so the
//! adapters' result types (BigDecimal, Float, Integer) compare by value.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::expr::{
    avg, avg_decimal, avg_distinct, count, count_distinct, count_of, max, min, sum, sum_distinct,
};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::Entry;

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("AG01", |db| Box::pin(ag01(db))),
    ("AG02", |db| Box::pin(ag02(db))),
    ("AG03", |db| Box::pin(ag03(db))),
    ("AG04", |db| Box::pin(ag04(db))),
    ("AG05", |db| Box::pin(ag05(db))),
    ("AG06", |db| Box::pin(ag06(db))),
    ("AG07", |db| Box::pin(ag07(db))),
];

pub fn install(_db: &Db) {}

/// A float at `n` digits; null stays null.
fn f(v: Option<f64>, n: usize) -> Value {
    v.map_or(Value::Null, |x| json!(format!("{x:.n$}")))
}

/// A decimal at `n` digits; null stays null.
fn d(v: Option<Decimal>, n: usize) -> Value {
    // `{:.n}` on a Decimal truncates; Ruby's `format("%.6f")` rounds half away from zero.
    v.map_or(Value::Null, |x| {
        let x = x.round_dp_with_strategy(
            n as u32,
            rust_decimal::RoundingStrategy::MidpointAwayFromZero,
        );
        json!(format!("{x:.n$}"))
    })
}

/// AG01: `average` over an integer, a decimal and a float column.
async fn ag01(_db: &Db) -> Value {
    let q = || Entry::query();
    let qty_dec = q().select(avg_decimal(Entry::qty)).one().await.unwrap();
    let price_dec = q().select(avg_decimal(Entry::price)).one().await.unwrap();
    json!({
        "qty": f(q().average(Entry::qty).await.unwrap(), 6),
        "price": f(q().average(Entry::price).await.unwrap(), 6),
        "ratio": f(q().average(Entry::ratio).await.unwrap(), 6),
        "qty_dec": d(qty_dec, 6),
        "price_dec": d(price_dec, 6),
        "where": f(q().filter(Entry::grp.eq("a")).average(Entry::qty).await.unwrap(), 6),
    })
}

/// AG02: `minimum` and `maximum` over integers, decimals, floats, dates and strings.
async fn ag02(_db: &Db) -> Value {
    let q = || Entry::query();
    json!({
        "qty": [q().minimum(Entry::qty).await.unwrap(), q().maximum(Entry::qty).await.unwrap()],
        "price": [d(q().minimum(Entry::price).await.unwrap(), 2), d(q().maximum(Entry::price).await.unwrap(), 2)],
        "ratio": [f(q().minimum(Entry::ratio).await.unwrap(), 3), f(q().maximum(Entry::ratio).await.unwrap(), 3)],
        "born": [
            q().minimum(Entry::born).await.unwrap().map(|x| x.to_string()),
            q().maximum(Entry::born).await.unwrap().map(|x| x.to_string()),
        ],
        "label": [q().minimum(Entry::label).await.unwrap(), q().maximum(Entry::label).await.unwrap()],
        "grp": [q().minimum(Entry::grp).await.unwrap(), q().maximum(Entry::grp).await.unwrap()],
    })
}

/// AG03: `sum` of columns and of an expression.
async fn ag03(_db: &Db) -> Value {
    let q = || Entry::query();
    let total = q()
        .select(sum(Entry::qty * Entry::price))
        .one()
        .await
        .unwrap();
    let scaled = q()
        .filter(Entry::grp.eq("b"))
        .select(sum(Entry::price * Decimal::from(2)))
        .one()
        .await
        .unwrap();
    json!({
        "qty": q().sum(Entry::qty).await.unwrap(),
        "price": d(q().sum(Entry::price).await.unwrap(), 2),
        "ratio": f(q().sum(Entry::ratio).await.unwrap(), 3),
        "expr": d(total, 2),
        "scaled": d(scaled, 2),
    })
}

/// AG04: `count(:all)` against `count(col)`, and `distinct` calculations.
async fn ag04(_db: &Db) -> Value {
    let q = || Entry::query();
    json!({
        "all": q().count().await.unwrap(),
        "qty": q().select(count_of(Entry::qty)).one().await.unwrap(),
        "label": q().select(count_of(Entry::label)).one().await.unwrap(),
        "distinct_grp": q().select(count_distinct(Entry::grp)).one().await.unwrap(),
        "distinct_label": q().select(count_distinct(Entry::label)).one().await.unwrap(),
        "sum_distinct_qty": q().select(sum_distinct(Entry::qty)).one().await.unwrap(),
        "avg_distinct_qty": f(q().select(avg_distinct(Entry::qty)).one().await.unwrap(), 6),
        "distinct_sum_qty": q().distinct().sum(Entry::qty).await.unwrap(),
    })
}

/// AG05: groups with `having`, and a group by two columns.
async fn ag05(_db: &Db) -> Value {
    let by_grp: Vec<(String, i64, i64)> = Entry::query()
        .group(Entry::grp)
        .select((Entry::grp, count(), count_of(Entry::qty)))
        .order(Entry::grp)
        .all()
        .await
        .unwrap();
    let busy: Vec<(String, i64)> = Entry::query()
        .group(Entry::grp)
        .having(count().gt(2))
        .select((Entry::grp, count()))
        .order(Entry::grp)
        .all()
        .await
        .unwrap();
    let by_qty: Vec<(String, i64)> = Entry::query()
        .group(Entry::grp)
        .having(count_of(Entry::qty).ge(2))
        .select((Entry::grp, count_of(Entry::qty)))
        .order(Entry::grp)
        .all()
        .await
        .unwrap();
    let pairs: Vec<(String, String, i64)> = Entry::query()
        .group((Entry::grp, Entry::sub))
        .select((Entry::grp, Entry::sub, count()))
        .order((Entry::grp, Entry::sub))
        .all()
        .await
        .unwrap();
    json!({"by_grp": by_grp, "busy": busy, "by_qty": by_qty, "pairs": pairs})
}

/// AG06: every aggregate over an empty set.
async fn ag06(_db: &Db) -> Value {
    let q = || Entry::query().filter(Entry::id.eq(Id::<Entry>::new(0)));
    json!({
        "count": q().count().await.unwrap(),
        "count_qty": q().select(count_of(Entry::qty)).one().await.unwrap(),
        "sum_qty": q().sum(Entry::qty).await.unwrap().unwrap_or(0),
        "sum_price": d(Some(q().sum(Entry::price).await.unwrap().unwrap_or_default()), 2),
        "avg": f(q().average(Entry::qty).await.unwrap(), 6),
        "min": q().minimum(Entry::qty).await.unwrap(),
        "max_price": d(q().maximum(Entry::price).await.unwrap(), 2),
        "max_born": q().maximum(Entry::born).await.unwrap().map(|x| x.to_string()),
        "max_label": q().maximum(Entry::label).await.unwrap(),
    })
}

/// AG07: per-group averages, minima, maxima and sums.
async fn ag07(_db: &Db) -> Value {
    type GroupStats = (
        String,
        Option<f64>,
        Option<Decimal>,
        Option<Date>,
        Option<i64>,
    );
    let rows: Vec<GroupStats> = Entry::query()
        .group(Entry::grp)
        .select((
            Entry::grp,
            avg(Entry::qty),
            min(Entry::price),
            max(Entry::born),
            sum(Entry::qty),
        ))
        .order(Entry::grp)
        .all()
        .await
        .unwrap();
    let out: Vec<Value> = rows
        .into_iter()
        .map(|(g, a, p, b, s)| json!([g, f(a, 6), d(p, 2), b.map(|x| x.to_string()), s]))
        .collect();
    json!(out)
}
