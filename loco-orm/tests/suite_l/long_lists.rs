//! A list longer than the driver's bind limit (SQLite 32766, PostgreSQL 65535) answers the same
//! rows as a short one, for every value type.

use super::common::{pg, sqlite};
use crate::scratch;
use chrono::{Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};
use rust_decimal::Decimal;
use uuid::Uuid;

/// Past both limits.
const LONG: usize = 66_000;

#[model(table_name = "long_values")]
pub struct LongValue {
    pub id: Uuid,
    pub double: f64,
    pub single: f32,
    pub price: Decimal,
    pub day: NaiveDate,
    pub at: chrono::DateTime<Utc>,
    pub local: NaiveDateTime,
    pub clock: NaiveTime,
    pub raw: Vec<u8>,
    pub name: String,
    pub total: i32,
}

#[model(table_name = "long_pairs", primary_key = (owner, seq))]
#[has_many(marks: LongMark, foreign_key = (owner, seq))]
pub struct LongPair {
    pub owner: Uuid,
    pub seq: i32,
    pub note: String,
}

#[model(table_name = "long_marks")]
#[belongs_to(pair: LongPair, foreign_key = (owner, seq))]
pub struct LongMark {
    pub id: i64,
    pub owner: Uuid,
    pub seq: i32,
    pub label: String,
}

const DOUBLES: [f64; 6] = [
    std::f64::consts::PI,
    0.1 + 0.2,
    f64::MAX,
    f64::MIN_POSITIVE,
    -1e-7,
    1e22,
];

fn uuid(n: usize) -> Uuid {
    Uuid::from_u128(0x1234_5678_9abc_4def_8000_0000_0000_0000 + n as u128)
}

fn row(n: usize) -> LongValue {
    let i = n as i64;
    let local = NaiveDate::from_ymd_opt(1960, 2, 29)
        .unwrap()
        .and_hms_micro_opt(23, 59, 59, 999_999)
        .unwrap()
        + Duration::days(i * 40)
        + Duration::microseconds(i);
    LongValue {
        id: uuid(n),
        double: DOUBLES.get(n).copied().unwrap_or(i as f64 / 7.0),
        single: 0.1 + n as f32,
        price: Decimal::new(i * 1_000_003 - 7, 4),
        day: local.date(),
        at: Utc.from_utc_datetime(&local),
        local,
        clock: NaiveTime::from_num_seconds_from_midnight_opt(
            (n % 86_400) as u32,
            (n as u32 % 1_000_000) * 1_000,
        )
        .unwrap(),
        raw: vec![0, 0x27, 0xff, (n >> 16) as u8, (n >> 8) as u8, n as u8],
        name: format!("it's \\ \"{n}\" ? $1"),
        total: n as i32 - 3,
    }
}

async fn databases(tag: &str) -> Vec<Db> {
    let path = scratch::path(format!("loco-orm-{tag}-{}.db", std::process::id()));
    let file = Db::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    let mut all = vec![sqlite().await, file];
    all.extend(pg(tag).await);
    for db in &all {
        let pg = db.dialect() == Dialect::Postgres;
        let ty = |pg_type: &'static str, lite: &'static str| if pg { pg_type } else { lite };
        for ddl in [
            format!(
                "CREATE TABLE long_values (id {} PRIMARY KEY, double {}, single {}, price {}, \
                 day date, at {}, local {}, clock time, raw {}, name text, total integer)",
                ty("uuid", "text"),
                ty("double precision", "real"),
                ty("real", "real"),
                ty("numeric", "decimal(20,4)"),
                ty("timestamptz", "datetime"),
                ty("timestamp", "datetime"),
                ty("bytea", "blob"),
            ),
            format!(
                "CREATE TABLE long_pairs (owner {}, seq integer, note text, PRIMARY KEY (owner, seq))",
                ty("uuid", "text")
            ),
            format!(
                "CREATE TABLE long_marks (id {}, owner {}, seq integer, label varchar(9))",
                ty("bigserial PRIMARY KEY", "integer PRIMARY KEY"),
                ty("uuid", "text")
            ),
            "CREATE INDEX long_marks_key ON long_marks (owner, seq)".to_string(),
        ] {
            raw::execute(&ddl).run().on(db).await.unwrap();
        }
    }
    all
}

/// The counts a short and a long list give: the long one is the short one and values no row has.
macro_rules! same_rows {
    ($db:expr, $($column:ident),*) => {$({
        let short: Vec<_> = (0..9).map(|n| row(n).$column).collect();
        let mut long: Vec<_> = (100..100 + LONG).map(|n| row(n).$column).collect();
        long.extend(short.iter().cloned());
        let name = stringify!($column);
        let found = LongValue::filter(LongValue::$column.in_list(short))
            .order(LongValue::total.asc()).all().on($db).await.unwrap();
        assert_eq!(found.len(), 9, "{name}");
        let many = LongValue::filter(LongValue::$column.in_list(long.clone()))
            .order(LongValue::total.asc()).all().on($db).await
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(found, many, "{name}");
        let rest = LongValue::filter(LongValue::$column.not_in_list(long))
            .count().on($db).await.unwrap();
        assert_eq!(rest, 3, "{name}");
    })*};
}

#[tokio::test]
async fn a_long_in_list_works_for_every_type() {
    for db in &databases("long_lists").await {
        for n in 0..12 {
            LongValue::create(row(n)).on(db).await.unwrap();
        }
        same_rows!(db, id, double, single, price, day, at, local, raw, name, total);
        // A day has fewer distinct seconds than the other columns have values.
        let clocks: Vec<_> = (0..LONG).map(|n| row(n).clock).collect();
        let found = LongValue::filter(LongValue::clock.in_list(clocks));
        assert_eq!(found.count().on(db).await.unwrap(), 12);
    }
}

#[tokio::test]
async fn a_long_list_deletes_and_updates() {
    for db in &databases("long_writes").await {
        for n in 0..12 {
            LongValue::create(row(n)).on(db).await.unwrap();
        }
        let ids = || (3..3 + LONG).map(uuid);
        let updated = LongValue::filter(LongValue::id.in_list(ids()))
            .change()
            .set(LongValue::total, -9)
            .update_all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(updated, 9);
        let gone = LongValue::filter(LongValue::id.in_list(ids()))
            .delete_all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(gone, 9);
        assert_eq!(LongValue::count().on(db).await.unwrap(), 3);
    }
}

#[tokio::test]
async fn find_many_takes_more_keys_than_the_bind_limit() {
    for db in &databases("long_find").await {
        let n = if db.dialect() == Dialect::Postgres {
            LONG
        } else {
            33_000
        };
        let pairs: Vec<LongPair> = (0..n)
            .map(|i| LongPair {
                owner: uuid(i / 2),
                seq: (i % 2) as i32,
                note: String::new(),
            })
            .collect();
        LongPair::insert_all(pairs).run().on(db).await.unwrap();
        let mut keys: Vec<(Uuid, i32)> = (0..n)
            .rev()
            .map(|i| (uuid(i / 2), (i % 2) as i32))
            .collect();
        let found = LongPair::query()
            .find_many(keys.clone())
            .on(db)
            .await
            .unwrap();
        assert!(found
            .iter()
            .map(|p| (p.owner, p.seq))
            .eq(keys.iter().copied()));
        assert_eq!(
            LongPair::find_many(keys.clone())
                .on(db)
                .await
                .unwrap()
                .len(),
            n
        );

        keys.push((uuid(n), 7));
        let missing = LongPair::query().find_many(keys).on(db).await.unwrap_err();
        assert!(missing.is_not_found());

        let missing = LongValue::query()
            .find_many([uuid(1), uuid(2)])
            .on(db)
            .await
            .unwrap_err();
        assert_eq!(
            missing.to_string(),
            LongValue::find_many([uuid(1), uuid(2)])
                .on(db)
                .await
                .unwrap_err()
                .to_string()
        );
    }
}

/// Thousands of composite keys: an `OR` of that size with an index on its columns takes
/// PostgreSQL's planner minutes, and it can't be cancelled.
#[tokio::test]
async fn long_lists_of_rows_are_planned_quickly() {
    for db in &databases("long_rows").await {
        let n = 12_000;
        let pair = |i: usize| (uuid(i / 2), (i % 2) as i32);
        let pairs = (0..n).map(|i| LongPair {
            owner: pair(i).0,
            seq: pair(i).1,
            note: String::new(),
        });
        LongPair::insert_all(pairs).run().on(db).await.unwrap();
        let marks = (0..n).map(|i| {
            LongMark::new()
                .set(LongMark::owner, pair(i).0)
                .set(LongMark::seq, pair(i).1)
                .set(LongMark::label, format!("m{}", i % 10))
        });
        LongMark::insert_all(marks).run().on(db).await.unwrap();

        let loaded = LongPair::query()
            .includes(LongPair::marks)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(loaded.len(), n);
        assert!(loaded.iter().all(|p| p.marks().len() == 1));

        // Within the bind limit, and past it.
        for total in [5_000, LONG] {
            let asked = LongPair::query().filter_keys((0..total).map(pair));
            let there = total.min(n) as i64;
            assert_eq!(asked.count().on(db).await.unwrap(), there);

            let rows = || {
                (0..total).map(|i| {
                    let (owner, seq) = pair(i);
                    (owner, seq, format!("m{}", i % 10))
                })
            };
            let columns = || (LongMark::owner, LongMark::seq, LongMark::label);
            let inside = LongMark::filter(columns().in_list(rows()));
            assert_eq!(inside.count().on(db).await.unwrap(), there);
            let outside = LongMark::filter(columns().not_in_list(rows()));
            assert_eq!(outside.count().on(db).await.unwrap(), n as i64 - there);
        }
    }
}
