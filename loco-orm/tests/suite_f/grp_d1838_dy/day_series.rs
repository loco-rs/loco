//! `sql::add_days` (D948) and a typed recursive CTE day series LEFT `JOINed` to events, the gap-filled
//! series. SQLite always; Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` "Generate a
//! day series with a recursive CTE" is `guide_daily_counts`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{add_days, count_distinct, count_of, date, select, val};

#[model(table_name = "ds_hits")]
pub struct Hit {
    pub id: Id<Hit>,
    pub visitor: i64,
    pub at: Timestamp,
}

#[model(table_name = "ds_days", primary_key = none)]
pub struct Day {
    pub day: Date,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE ds_hits (id INTEGER PRIMARY KEY AUTOINCREMENT, visitor INTEGER NOT NULL, at TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS ds_hits",
    "CREATE TABLE ds_hits (id bigserial PRIMARY KEY, visitor bigint NOT NULL, at timestamptz NOT NULL)",
];

const fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

/// Every day from `first` to `last` with its hit and visitor counts, 0 for an empty day.
async fn guide_daily_counts(db: &Db, first: Date, last: Date) -> Result<Vec<(Date, i64, i64)>> {
    let days = Query::<Day>::recursive_cte(select(val(first)), |days| {
        days.filter(Day::day.lt(last)).select(add_days(Day::day, 1))
    });
    days.left_join_on::<Hit, _, _>(date(Hit::at).eq(Day::day))
        .order(Day::day)
        .group(Day::day)
        .select((Day::day, count_of(Hit::id), count_distinct(Hit::visitor)))
        .all()
        .on(db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for sql in [
        "INSERT INTO ds_hits (visitor, at) VALUES (1, '2025-01-30 10:00:00')",
        "INSERT INTO ds_hits (visitor, at) VALUES (1, '2025-01-30 11:00:00')",
        "INSERT INTO ds_hits (visitor, at) VALUES (2, '2025-01-30 12:00:00')",
        "INSERT INTO ds_hits (visitor, at) VALUES (3, '2025-02-02 09:00:00')",
    ] {
        raw::execute(sql).run().on(db).await?;
    }
    // Across a month end; the days with no hit are present with zeros.
    let rows = guide_daily_counts(db, d(2025, 1, 29), d(2025, 2, 3)).await?;
    assert_eq!(
        rows,
        vec![
            (d(2025, 1, 29), 0, 0),
            (d(2025, 1, 30), 3, 2),
            (d(2025, 1, 31), 0, 0),
            (d(2025, 2, 1), 0, 0),
            (d(2025, 2, 2), 1, 1),
            (d(2025, 2, 3), 0, 0),
        ]
    );
    // A one-day series.
    assert_eq!(
        guide_daily_counts(db, d(2025, 1, 30), d(2025, 1, 30))
            .await?
            .len(),
        1
    );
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
        eprintln!("day_series: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE ds_hits").run().on(&db).await?;
    Ok(())
}
