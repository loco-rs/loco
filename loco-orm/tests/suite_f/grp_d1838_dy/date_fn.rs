//! `loco_orm::sql::date` (D941): the calendar date of a timestamp, `date(x)` on SQLite and
//! `CAST(x AS DATE)` on PostgreSQL. SQLite always; Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §172 is `guide_date`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{count, date};

#[model(table_name = "dtf_events")]
pub struct Event {
    pub id: Id<Event>,
    pub at: Option<NaiveDateTime>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE dtf_events (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS dtf_events",
    "CREATE TABLE dtf_events (id bigserial PRIMARY KEY, at timestamp)",
];

/// `Event.group("date(at)").order("date(at)").pluck("date(at)", "count(*)")`, typed.
async fn guide_date(db: &Db) -> Result<Vec<(Option<NaiveDate>, i64)>> {
    Event::query()
        .group(date(Event::at))
        .select((date(Event::at), count()))
        .order(date(Event::at))
        .all()
        .on(db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for at in [
        "2024-03-05 00:00:01",
        "2024-03-05 23:59:59",
        "2024-03-06 12:00:00",
    ] {
        raw::execute(&format!("INSERT INTO dtf_events (at) VALUES ('{at}')"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute("INSERT INTO dtf_events (at) VALUES (NULL)")
        .run()
        .on(db)
        .await?;
    let rows = guide_date(db).await?;
    let d = |day| NaiveDate::from_ymd_opt(2024, 3, day);
    let mut got = rows.clone();
    got.sort_by_key(|(day, _)| *day);
    assert_eq!(got, vec![(None, 1), (d(5), 2), (d(6), 1)]);
    // A filter on the date, and a date of a NULL timestamp is NULL.
    let on_fifth = Event::filter(date(Event::at).eq(NaiveDate::from_ymd_opt(2024, 3, 5).unwrap()))
        .count()
        .on(db)
        .await?;
    assert_eq!(on_fifth, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("date_fn: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE dtf_events").run().on(&db).await?;
    Ok(())
}
