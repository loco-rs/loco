//! D779: array columns of `timestamp`, `timestamptz` and `numeric`, round-tripped on
//! PostgreSQL; SQLite has no arrays and says so.
#![allow(clippy::unwrap_used, clippy::panic)]

use chrono::{NaiveDate, TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Decimal, NaiveDateTime, Timestamp};

#[model(table = "in_arr_elems")]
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

fn naive(h: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2024, 5, 6)
        .unwrap()
        .and_hms_micro_opt(h, 30, 15, 123_456)
        .unwrap()
}

#[tokio::test]
async fn postgres_round_trip() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_arr_elems",
        "CREATE TABLE in_arr_elems (id bigserial PRIMARY KEY, at timestamp[] NOT NULL, \
         zoned timestamptz[] NOT NULL, prices numeric[] NOT NULL, maybe numeric[])",
    ] {
        raw::execute(sql).run(&db).await.unwrap();
    }
    let zoned = vec![Utc.with_ymd_and_hms(2024, 5, 6, 7, 8, 9).unwrap()];
    let row = Elems::new()
        .at(vec![naive(1), naive(2)])
        .zoned(zoned.clone())
        .prices(vec![dec("1.50"), dec("-0.25")])
        .maybe(Some(vec![dec("3")]))
        .create(&db)
        .await
        .unwrap();
    let found = Elems::find(row.id, &db).await.unwrap();
    assert_eq!(found.at, vec![naive(1), naive(2)]);
    assert_eq!(found.zoned, zoned);
    assert_eq!(found.prices, vec![dec("1.50"), dec("-0.25")]);
    assert_eq!(found.maybe, Some(vec![dec("3")]));
    raw::execute("DROP TABLE in_arr_elems")
        .run(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_has_no_arrays() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE in_arr_elems (id integer PRIMARY KEY, at text, zoned text, prices text, maybe text)",
    )
    .run(&db)
    .await
    .unwrap();
    let made = Elems::new()
        .at(vec![naive(1)])
        .zoned(vec![])
        .prices(vec![dec("1")])
        .maybe(None)
        .create(&db)
        .await;
    assert!(
        matches!(made, Err(loco_orm::error::Error::Unsupported { .. })),
        "{made:?}"
    );
}
