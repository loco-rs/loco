//! `loco_orm::sql::days_between` (unit SR, D1963): whole days between two date columns, the same
//! number on SQLite (`julianday`) and PostgreSQL (`date - date`). SQLite always; Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` is `guide_days_between`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::days_between;

#[model(table_name = "srd_jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub due: Option<Date>,
    pub started: Option<Date>,
}

#[model(table_name = "srd_stamps")]
pub struct Stamp {
    pub id: Id<Stamp>,
    pub later: Timestamp,
    pub earlier: Timestamp,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE srd_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, due TEXT, started TEXT)",
    "CREATE TABLE srd_stamps (id INTEGER PRIMARY KEY AUTOINCREMENT, later TEXT NOT NULL, earlier TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS srd_jobs",
    "DROP TABLE IF EXISTS srd_stamps",
    "CREATE TABLE srd_jobs (id bigserial PRIMARY KEY, due date, started date)",
    "CREATE TABLE srd_stamps (id bigserial PRIMARY KEY, later timestamptz NOT NULL, earlier timestamptz NOT NULL)",
];

/// `Job.pick(Arel.sql("due - started"))`, typed; usable in a filter too.
async fn guide_days_between(db: &Db) -> Result<()> {
    let days: Vec<Option<i64>> = Job::query()
        .select(days_between(Job::due, Job::started))
        .order(Job::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(days, vec![Some(10), Some(-3), Some(0), None]);
    // Filtered: jobs more than a week late.
    let late = Job::query()
        .filter(days_between(Job::due, Job::started).gt(7))
        .count()
        .on(db)
        .await?;
    assert_eq!(late, 1);
    Ok(())
}

/// Timestamps count calendar dates (`a::date - b::date`): 23:59 -> 00:01 the next day is one day,
/// 00:01 -> 23:59 the same day is none.
async fn timestamps_cross_midnight(db: &Db) -> Result<()> {
    for (later, earlier) in [
        ("2024-03-02 00:01:00+00:00", "2024-03-01 23:59:00+00:00"),
        ("2024-03-01 23:59:00+00:00", "2024-03-01 00:01:00+00:00"),
        ("2024-03-04 12:00:00+00:00", "2024-03-01 18:00:00+00:00"),
    ] {
        raw::execute(&format!(
            "INSERT INTO srd_stamps (later, earlier) VALUES ('{later}', '{earlier}')"
        ))
        .run()
        .on(db)
        .await?;
    }
    let days: Vec<Option<i64>> = Stamp::query()
        .select(days_between(Stamp::later, Stamp::earlier))
        .order(Stamp::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(days, vec![Some(1), Some(0), Some(3)]);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (due, started) in [
        ("'2024-03-11'", "'2024-03-01'"),
        ("'2024-03-01'", "'2024-03-04'"),
        ("'2024-03-01'", "'2024-03-01'"),
        ("NULL", "'2024-03-01'"),
    ] {
        raw::execute(&format!(
            "INSERT INTO srd_jobs (due, started) VALUES ({due}, {started})"
        ))
        .run()
        .on(db)
        .await?;
    }
    guide_days_between(db).await?;
    timestamps_cross_midnight(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sr_days_between: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE srd_jobs").run().on(&db).await?;
    raw::execute("DROP TABLE srd_stamps").run().on(&db).await?;
    Ok(())
}
