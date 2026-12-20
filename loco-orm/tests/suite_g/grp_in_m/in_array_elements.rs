//! D779: array columns of `timestamp`, `timestamptz` and `numeric`, round-tripped on
//! PostgreSQL; SQLite has no arrays and says so.
#![allow(clippy::unwrap_used, clippy::panic)]

use chrono::{NaiveDate, TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Decimal, NaiveDateTime, Timestamp};

#[model(table_name = "in_arr_elems")]
pub struct Elems {
    pub id: Id<Elems>,
    pub at: Vec<NaiveDateTime>,
    pub zoned: Vec<Timestamp>,
    pub prices: Vec<Decimal>,
    pub maybe: Option<Vec<Decimal>>,
}

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

const fn naive(h: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2024, 5, 6)
        .unwrap()
        .and_hms_micro_opt(h, 30, 15, 123_456)
        .unwrap()
}

#[tokio::test]
async fn postgres_round_trip() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_arr_elems",
        "CREATE TABLE in_arr_elems (id bigserial PRIMARY KEY, at timestamp[] NOT NULL, \
         zoned timestamptz[] NOT NULL, prices numeric[] NOT NULL, maybe numeric[])",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let zoned = vec![Utc.with_ymd_and_hms(2024, 5, 6, 7, 8, 9).unwrap()];
    let row = Elems::new()
        .set(Elems::at, vec![naive(1), naive(2)])
        .set(Elems::zoned, zoned.clone())
        .set(Elems::prices, vec![dec("1.50"), dec("-0.25")])
        .set(Elems::maybe, Some(vec![dec("3")]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Elems::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.at, vec![naive(1), naive(2)]);
    assert_eq!(found.zoned, zoned);
    assert_eq!(found.prices, vec![dec("1.50"), dec("-0.25")]);
    assert_eq!(found.maybe, Some(vec![dec("3")]));
    raw::execute("DROP TABLE in_arr_elems")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_has_no_arrays() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE in_arr_elems (id integer PRIMARY KEY, at text, zoned text, prices text, maybe text)",
    )
    .run().on(&db)
    .await
    .unwrap();
    let made = Elems::new()
        .set(Elems::at, vec![naive(1)])
        .set(Elems::zoned, vec![])
        .set(Elems::prices, vec![dec("1")])
        .set(Elems::maybe, None)
        .create()
        .on(&db)
        .await;
    assert!(
        matches!(made, Err(loco_orm::error::Error::Unsupported { .. })),
        "{made:?}"
    );
}

#[model(table_name = "in_arr_nulls")]
pub struct Holes {
    pub id: Id<Holes>,
    pub ints: Vec<Option<i32>>,
    pub words: Vec<Option<String>>,
    pub prices: Vec<Option<Decimal>>,
}

/// D780: `Vec<Option<T>>` holds NULL elements and reads them back.
#[tokio::test]
async fn postgres_nullable_elements() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_arr_nulls",
        "CREATE TABLE in_arr_nulls (id bigserial PRIMARY KEY, ints integer[] NOT NULL, \
         words text[] NOT NULL, prices numeric[] NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let row = Holes::new()
        .set(Holes::ints, vec![Some(1), None, Some(3)])
        .set(Holes::words, vec![None, Some("a".into())])
        .set(Holes::prices, vec![Some(dec("2.5")), None])
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Holes::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.ints, vec![Some(1), None, Some(3)]);
    assert_eq!(found.words, vec![None, Some("a".to_owned())]);
    assert_eq!(found.prices, vec![Some(dec("2.5")), None]);
    raw::execute("DROP TABLE in_arr_nulls")
        .run()
        .on(&db)
        .await
        .unwrap();
}
