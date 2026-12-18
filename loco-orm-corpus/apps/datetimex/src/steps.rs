//! Datetimex steps DX01..DX07 (D2402): instants in `datetime` and `timestamptz` columns, precision, ranges, dates, times, infinity.

use std::future::Future;
use std::pin::Pin;

use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Limit, Stamp};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("DX01", |db| Box::pin(x01(db))),
    ("DX02", |db| Box::pin(x02(db))),
    ("DX03", |db| Box::pin(x03(db))),
    ("DX04", |db| Box::pin(x04(db))),
    ("DX05", |db| Box::pin(x05(db))),
    ("DX06", |db| Box::pin(x06(db))),
    ("DX07", |db| Box::pin(x07(db))),
];

fn t(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, nanos: u32) -> Timestamp {
    Utc.from_utc_datetime(
        &NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_nano_opt(h, mi, s, nanos)
            .unwrap(),
    )
}

fn iso(t: &Option<Timestamp>) -> Value {
    t.as_ref().map_or(Value::Null, |t| {
        json!(t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string())
    })
}
fn iso_naive(t: &Option<NaiveDateTime>) -> Value {
    t.as_ref().map_or(Value::Null, |t| {
        json!(t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string())
    })
}
fn tod(t: &Option<Time>) -> Value {
    t.as_ref()
        .map_or(Value::Null, |t| json!(t.format("%H:%M:%S.%6f").to_string()))
}

async fn raw_cols(db: &Db, id: i64, cols: &[&str]) -> Vec<Option<String>> {
    let mut out = Vec::new();
    for c in cols {
        let (v,) = raw::query::<(Option<String>,)>(&format!(
            "select cast({c} as text) from stamps where id = {id}"
        ))
        .one(db)
        .await
        .unwrap();
        out.push(v);
    }
    out
}

async fn names(db: &Db, cond: Cond<Stamp>) -> Value {
    json!(Stamp::filter(cond)
        .order(Stamp::id)
        .select(Stamp::name)
        .all(db)
        .await
        .unwrap())
}

/// datetimex.01 one instant in a `datetime` and a `timestamptz` column.
async fn x01(db: &Db) -> Value {
    let at = t(2026, 3, 10, 9, 30, 0, 123_456_000);
    let s = Stamp::new()
        .set(Stamp::name, "one")
        .set(Stamp::plain, Some(at.naive_utc()))
        .set(Stamp::zoned, Some(at))
        .create(db)
        .await
        .unwrap();
    let r = Stamp::find(s.id, db).await.unwrap();
    json!({"read": [iso_naive(&r.plain), iso(&r.zoned)], "stored": raw_cols(db, *s.id.get(), &["plain", "zoned"]).await,
           "same": r.plain.map(|p| p.and_utc()) == r.zoned})
}

/// datetimex.02 an instant given with an offset.
async fn x02(db: &Db) -> Value {
    let at: Timestamp = DateTime::parse_from_rfc3339("2026-03-10T18:30:00+09:00")
        .unwrap()
        .with_timezone(&Utc);
    let s = Stamp::new()
        .set(Stamp::name, "offset")
        .set(Stamp::plain, Some(at.naive_utc()))
        .set(Stamp::zoned, Some(at))
        .create(db)
        .await
        .unwrap();
    let r = Stamp::find(s.id, db).await.unwrap();
    json!({"read": [iso_naive(&r.plain), iso(&r.zoned)], "stored": raw_cols(db, *s.id.get(), &["plain", "zoned"]).await,
           "instant": at.format("%Y-%m-%dT%H:%M:%SZ").to_string()})
}

/// datetimex.03 truncation at precision 6, 3 and 0 on both column types.
async fn x03(db: &Db) -> Value {
    let at = t(2026, 3, 10, 9, 30, 59, 999_999_999);
    let s = Stamp::new()
        .set(Stamp::name, "cut")
        .set(Stamp::plain, Some(at.naive_utc()))
        .set(Stamp::plain3, Some(at.naive_utc()))
        .set(Stamp::plain0, Some(at.naive_utc()))
        .set(Stamp::zoned, Some(at))
        .set(Stamp::zoned3, Some(at))
        .set(Stamp::zoned0, Some(at))
        .create(db)
        .await
        .unwrap();
    let r = Stamp::find(s.id, db).await.unwrap();
    json!({"read": [iso_naive(&r.plain), iso_naive(&r.plain3), iso_naive(&r.plain0), iso(&r.zoned), iso(&r.zoned3), iso(&r.zoned0)],
           "stored": raw_cols(db, *s.id.get(), &["plain", "plain3", "plain0", "zoned", "zoned3", "zoned0"]).await})
}

/// datetimex.04 ranges, equality, order, min and max on both column types.
async fn x04(db: &Db) -> Value {
    for h in 8..=13 {
        Stamp::new()
            .set(Stamp::name, format!("h{h}"))
            .set(Stamp::plain, Some(t(2026, 3, 11, h, 0, 0, 0).naive_utc()))
            .set(Stamp::zoned, Some(t(2026, 3, 11, h, 0, 0, 0)))
            .create(db)
            .await
            .unwrap();
    }
    let lo = t(2026, 3, 11, 9, 0, 0, 0);
    let hi = t(2026, 3, 11, 12, 0, 0, 0);
    let (nlo, nhi) = (lo.naive_utc(), hi.naive_utc());
    let hs = || Stamp::name.like("h%");
    let plain = json!({
        "closed": names(db, Stamp::plain.between(nlo, nhi)).await,
        "exclusive": names(db, Stamp::plain.ge(nlo) & Stamp::plain.lt(nhi)).await,
        "beginless": names(db, Stamp::plain.le(nlo)).await,
        "endless": names(db, Stamp::plain.ge(nhi)).await,
        "before": names(db, Stamp::plain.lt(nlo)).await,
        "eq": names(db, Stamp::plain.eq(nlo)).await,
        "desc": Stamp::filter(Stamp::plain.between(nlo, nhi)).order(Stamp::plain.desc()).select(Stamp::name).all(db).await.unwrap(),
        "min": iso_naive(&Stamp::filter(hs()).minimum(Stamp::plain, db).await.unwrap()),
        "max": iso_naive(&Stamp::filter(hs()).maximum(Stamp::plain, db).await.unwrap()),
    });
    let zoned = json!({
        "closed": names(db, Stamp::zoned.between(lo, hi)).await,
        "exclusive": names(db, Stamp::zoned.ge(lo) & Stamp::zoned.lt(hi)).await,
        "beginless": names(db, Stamp::zoned.le(lo)).await,
        "endless": names(db, Stamp::zoned.ge(hi)).await,
        "before": names(db, Stamp::zoned.lt(lo)).await,
        "eq": names(db, Stamp::zoned.eq(lo)).await,
        "desc": Stamp::filter(Stamp::zoned.between(lo, hi)).order(Stamp::zoned.desc()).select(Stamp::name).all(db).await.unwrap(),
        "min": iso(&Stamp::filter(hs()).minimum(Stamp::zoned, db).await.unwrap()),
        "max": iso(&Stamp::filter(hs()).maximum(Stamp::zoned, db).await.unwrap()),
    });
    json!({"plain": plain, "zoned": zoned})
}

/// datetimex.05 a date column: between, group, min, max, order.
async fn x05(db: &Db) -> Value {
    for (n, y, m, d) in [
        ("d1", 2026, 3, 1),
        ("d2", 2026, 3, 1),
        ("d3", 2026, 3, 15),
        ("d4", 2026, 4, 1),
        ("d5", 2025, 12, 31),
    ] {
        Stamp::new()
            .set(Stamp::name, n)
            .set(Stamp::day, Some(NaiveDate::from_ymd_opt(y, m, d).unwrap()))
            .create(db)
            .await
            .unwrap();
    }
    let rel = || Stamp::name.in_list(["d1", "d2", "d3", "d4", "d5"]);
    let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let grouped: Vec<(Option<Date>, i64)> = Stamp::filter(rel())
        .group(Stamp::day)
        .order(Stamp::day)
        .select((Stamp::day, loco_orm::sql::count()))
        .all(db)
        .await
        .unwrap();
    json!({"between": names(db, rel() & Stamp::day.between(d(2026, 3, 1), d(2026, 3, 31))).await,
           "exact": names(db, rel() & Stamp::day.eq(d(2026, 3, 1))).await,
           "grouped": grouped.iter().map(|(k, v)| json!([k.map(|k| k.to_string()), v])).collect::<Vec<_>>(),
           "min": Stamp::filter(rel()).minimum(Stamp::day, db).await.unwrap().map(|d| d.to_string()),
           "max": Stamp::filter(rel()).maximum(Stamp::day, db).await.unwrap().map(|d| d.to_string()),
           "desc": Stamp::filter(rel()).order(Stamp::day.desc()).order(Stamp::id).select(Stamp::name).all(db).await.unwrap(),
           "distinct": Stamp::filter(rel()).select(Stamp::day).distinct().size(db).await.unwrap(),
           "excl": names(db, rel() & Stamp::day.lt(d(2026, 3, 15))).await})
}

/// datetimex.06 a time-of-day column.
async fn x06(db: &Db) -> Value {
    let c = |h, m, s, n| NaiveTime::from_hms_nano_opt(h, m, s, n).unwrap();
    for (n, tm) in [
        ("c1", c(23, 59, 59, 999_999_000)),
        ("c2", c(0, 0, 0, 0)),
        ("c3", c(12, 30, 45, 500_000_000)),
        ("c4", c(8, 0, 0, 0)),
    ] {
        Stamp::new()
            .set(Stamp::name, n)
            .set(Stamp::clock, Some(tm))
            .create(db)
            .await
            .unwrap();
    }
    let rel = || Stamp::name.in_list(["c1", "c2", "c3", "c4"]);
    let read: Vec<Value> = Stamp::filter(rel())
        .order(Stamp::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| tod(&s.clock))
        .collect();
    let (stored,): (Option<String>,) =
        raw::query("select cast(clock as text) from stamps where name = 'c1'")
            .one(db)
            .await
            .unwrap();
    json!({"read": read,
           "order": Stamp::filter(rel()).order(Stamp::clock).select(Stamp::name).all(db).await.unwrap(),
           "between": names(db, rel() & Stamp::clock.between(c(8, 0, 0, 0), c(12, 30, 45, 500_000_000))).await,
           "min": tod(&Stamp::filter(rel()).minimum(Stamp::clock, db).await.unwrap()),
           "max": tod(&Stamp::filter(rel()).maximum(Stamp::clock, db).await.unwrap()),
           "stored": [stored]})
}

fn inf<T: Copy + std::fmt::Display>(
    v: &Option<Infinitable<T>>,
    fmt: impl Fn(&T) -> String,
) -> Value {
    match v {
        None => Value::Null,
        Some(Infinitable::Infinity) => json!("infinity"),
        Some(Infinitable::NegInfinity) => json!("-infinity"),
        Some(Infinitable::Finite(x)) => json!(fmt(x)),
    }
}

/// datetimex.07 PostgreSQL `infinity` in a date, a timestamp and a timestamptz column.
async fn x07(db: &Db) -> Value {
    if db.dialect() != loco_orm::Dialect::Postgres {
        return json!({"n_a": "sqlite"});
    }
    let fin = t(2026, 3, 10, 0, 0, 0, 0);
    let fin_day = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    Limit::new()
        .set(Limit::name, "fin")
        .set(Limit::day, Some(Infinitable::Finite(fin_day)))
        .set(Limit::plain, Some(Infinitable::Finite(fin.naive_utc())))
        .set(Limit::zoned, Some(Infinitable::Finite(fin)))
        .create(db)
        .await
        .unwrap();
    Limit::new()
        .set(Limit::name, "pos")
        .set(Limit::day, Some(Infinitable::Infinity))
        .set(Limit::plain, Some(Infinitable::Infinity))
        .set(Limit::zoned, Some(Infinitable::Infinity))
        .create(db)
        .await
        .unwrap();
    Limit::new()
        .set(Limit::name, "neg")
        .set(Limit::day, Some(Infinitable::NegInfinity))
        .set(Limit::plain, Some(Infinitable::NegInfinity))
        .set(Limit::zoned, Some(Infinitable::NegInfinity))
        .create(db)
        .await
        .unwrap();
    let rows: Vec<Value> = Limit::query()
        .order(Limit::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|l| {
            json!([
                l.name,
                inf(&l.day, |d| d.to_string()),
                inf(&l.plain, |p| p.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string()),
                inf(&l.zoned, |z| z.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string())
            ])
        })
        .collect();
    let lnames = |cond: Cond<Limit>| async move {
        json!(Limit::filter(cond)
            .order(Limit::id)
            .select(Limit::name)
            .all(db)
            .await
            .unwrap())
    };
    let stored: Vec<(Option<String>, Option<String>, Option<String>)> = raw::query(
        "select cast(day as text), cast(plain as text), cast(zoned as text) from limits order by id",
    )
    .all(db)
    .await
    .unwrap();
    json!({"rows": rows,
           "order": Limit::query().order(Limit::day).select(Limit::name).all(db).await.unwrap(),
           "desc": Limit::query().order(Limit::zoned.desc()).select(Limit::name).all(db).await.unwrap(),
           "pos": lnames(Limit::day.eq(Infinitable::Infinity)).await,
           "neg": lnames(Limit::plain.eq(Infinitable::NegInfinity)).await,
           "finite": lnames(Limit::zoned.ne(Infinitable::Infinity) & Limit::zoned.ne(Infinitable::NegInfinity)).await,
           "before_inf": lnames(Limit::day.lt(Infinitable::Infinity)).await,
           "stored": stored.iter().map(|(a, b, c)| json!([a, b, c])).collect::<Vec<_>>()})
}
