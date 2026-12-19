//! What Rails writes into a SQLite database that loco-orm then reads (unit XB, D1910): a Date given
//! to a datetime column is the bare date text, and a time column is `2000-01-01 HH:MM:SS[.ffffff]`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use chrono::{NaiveDate, NaiveTime, TimeZone, Utc};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xb_dt_events")]
pub struct Ev {
    pub id: Id<Ev>,
    pub at: Option<Timestamp>,
    pub stamp: Option<NaiveDateTime>,
    pub clock: Option<Time>,
}

#[tokio::test]
async fn sqlite_reads_the_text_rails_writes() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "CREATE TABLE xb_dt_events (id INTEGER PRIMARY KEY, at TEXT, stamp TEXT, clock TEXT)",
        // Rails: a Date assigned to a datetime column; a time with and without microseconds.
        "INSERT INTO xb_dt_events (at, stamp, clock) VALUES ('2026-03-02', '2026-03-02', '2000-01-01 12:34:56.789000')",
        "INSERT INTO xb_dt_events (at, stamp, clock) VALUES ('2026-03-02 10:00:00', '2026-03-02 10:00:00.5', '2000-01-01 00:00:00')",
        // What loco-orm wrote before: the bare time.
        "INSERT INTO xb_dt_events (at, stamp, clock) VALUES (NULL, NULL, '23:59:59.999999')",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let rows = Ev::query().order(Ev::id).all().on(&db).await.unwrap();
    let midnight = Utc.with_ymd_and_hms(2026, 3, 2, 0, 0, 0).unwrap();
    assert_eq!(rows[0].at, Some(midnight));
    assert_eq!(
        rows[0].stamp,
        Some(
            NaiveDate::from_ymd_opt(2026, 3, 2)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        )
    );
    assert_eq!(
        rows[0].clock,
        NaiveTime::from_hms_micro_opt(12, 34, 56, 789_000)
    );
    assert_eq!(
        rows[1].at,
        Some(Utc.with_ymd_and_hms(2026, 3, 2, 10, 0, 0).unwrap())
    );
    assert_eq!(rows[1].clock, NaiveTime::from_hms_opt(0, 0, 0));
    assert_eq!(
        rows[2].clock,
        NaiveTime::from_hms_micro_opt(23, 59, 59, 999_999)
    );
}
