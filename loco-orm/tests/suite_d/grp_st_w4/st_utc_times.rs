//! Time-zone-aware attributes (`time_zone_aware_attributes`, `datetime_with_timezone_awareness`,
//! the pg/timestamp zone rows; ST, D1424). loco-orm has one zone: a `Timestamp` is a UTC instant. An
//! offset time converts on the way in and the instant, not the offset, is stored and read back, on
//! both dialects. Per-attribute zone conversion is an intentional divergence (R17).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use chrono::{DateTime, FixedOffset, Utc};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_utc_times")]
pub struct UtcTime {
    pub id: Id<UtcTime>,
    pub at: Timestamp,
    pub ats: Vec<Timestamp>,
}

async fn round_trip(db: &Db, ddl: &str) {
    raw::execute("DROP TABLE IF EXISTS st_utc_times")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(ddl).run().on(db).await.unwrap();
    let local: DateTime<FixedOffset> =
        DateTime::parse_from_rfc3339("2020-01-01T12:00:00+05:00").unwrap();
    let other: DateTime<FixedOffset> =
        DateTime::parse_from_rfc3339("2020-06-01T00:30:00-08:00").unwrap();
    let row = UtcTime::new()
        .set(UtcTime::at, local.with_timezone(&Utc))
        .set(
            UtcTime::ats,
            vec![local.with_timezone(&Utc), other.with_timezone(&Utc)],
        )
        .create()
        .on(db)
        .await
        .unwrap();
    let row = UtcTime::find(row.id).on(db).await.unwrap();
    assert_eq!(row.at, local);
    assert_eq!(row.at.to_rfc3339(), "2020-01-01T07:00:00+00:00");
    assert_eq!(
        row.ats,
        [local.with_timezone(&Utc), other.with_timezone(&Utc)]
    );
    assert_eq!(row.ats[1].to_rfc3339(), "2020-06-01T08:30:00+00:00");
    // the stored value is unchanged by a reload: nothing is dirty
    assert!(!row.change().has_changes_to_save());
}

#[tokio::test]
async fn offset_times_are_stored_as_utc_instants_on_postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    round_trip(
        &db,
        "CREATE TABLE st_utc_times (id bigserial PRIMARY KEY, at timestamptz NOT NULL, ats timestamptz[] NOT NULL)",
    )
    .await;
}

#[model(table_name = "st_utc_one")]
pub struct UtcOne {
    pub id: Id<UtcOne>,
    pub at: Timestamp,
}

#[tokio::test]
async fn offset_times_are_stored_as_utc_instants_on_sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE st_utc_one (id integer PRIMARY KEY AUTOINCREMENT, at datetime NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let local = DateTime::parse_from_rfc3339("2020-01-01T12:00:00+05:00").unwrap();
    let row = UtcOne::new()
        .set(UtcOne::at, local.with_timezone(&Utc))
        .create()
        .on(&db)
        .await
        .unwrap();
    let row = UtcOne::find(row.id).on(&db).await.unwrap();
    assert_eq!(row.at, local);
    assert_eq!(row.at.to_rfc3339(), "2020-01-01T07:00:00+00:00");
    assert!(!row.change().has_changes_to_save());
}
