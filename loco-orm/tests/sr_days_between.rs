//! `loco_orm::sql::days_between` (unit SR, D786): whole days between two date columns, the same
//! number on SQLite (`julianday`) and PostgreSQL (`date - date`). SQLite always; Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` is `guide_days_between`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::days_between;

#[model(table = "srd_jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub due: Option<Date>,
    pub started: Option<Date>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE srd_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, due TEXT, started TEXT)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS srd_jobs",
    "CREATE TABLE srd_jobs (id bigserial PRIMARY KEY, due date, started date)",
];

/// `Job.pick(Arel.sql("due - started"))`, typed; usable in a filter too.
async fn guide_days_between(db: &Db) -> Result<()> {
    let days: Vec<Option<i64>> = Job::query()
        .select(days_between(Job::due, Job::started))
        .order_by(Job::id)
        .all(db)
        .await?;
    assert_eq!(days, vec![Some(10), Some(-3), Some(0), None]);
    // Filtered: jobs more than a week late.
    let late = Job::query()
        .filter(days_between(Job::due, Job::started).gt(7))
        .count(db)
        .await?;
    assert_eq!(late, 1);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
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
        .run(db)
        .await?;
    }
    guide_days_between(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("sr_days_between: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE srd_jobs").run(&db).await?;
    Ok(())
}
