//! `Correlated::scalar` and `sql::seconds_between` (D947): `UPDATE visits SET ended_at = (SELECT
//! MAX(at) FROM evts WHERE visit_id = visits.id), duration_s = <seconds between>`. SQLite always;
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` "Set a column from a subquery" is
//! `guide_close_visits`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{max, seconds_between};

#[model(table_name = "cs_visits")]
pub struct Vis {
    pub id: Id<Vis>,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub duration_s: Option<i64>,
}

#[model(table_name = "cs_evts")]
pub struct Evt {
    pub id: Id<Evt>,
    pub vis_id: Id<Vis>,
    pub at: Timestamp,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE cs_visits (id INTEGER PRIMARY KEY AUTOINCREMENT, started_at TEXT NOT NULL, ended_at TEXT, duration_s INTEGER)",
    "CREATE TABLE cs_evts (id INTEGER PRIMARY KEY AUTOINCREMENT, vis_id INTEGER NOT NULL, at TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS cs_evts",
    "DROP TABLE IF EXISTS cs_visits",
    "CREATE TABLE cs_visits (id bigserial PRIMARY KEY, started_at timestamptz NOT NULL, ended_at timestamptz, duration_s bigint)",
    "CREATE TABLE cs_evts (id bigserial PRIMARY KEY, vis_id bigint NOT NULL, at timestamptz NOT NULL)",
];

/// `Visit.where(ended_at: nil).update_all("ended_at = (SELECT MAX(at) ...), duration_s = ...")`, typed.
async fn guide_close_visits(db: &Db) -> Result<u64> {
    let last_event = || {
        Evt::query()
            .correlate::<Vis>()
            .filter(Evt::vis_id.eq(Vis::id))
            .scalar(max(Evt::at))
    };
    Vis::filter(Vis::ended_at.is_null())
        .change()
        .set(Vis::ended_at, last_event())
        .set(
            Vis::duration_s,
            seconds_between(last_event(), Vis::started_at),
        )
        .update_all()
        .on(db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for sql in [
        "INSERT INTO cs_visits (started_at) VALUES ('2025-01-01 00:00:00')",
        "INSERT INTO cs_visits (started_at) VALUES ('2025-01-01 01:00:00')",
        "INSERT INTO cs_visits (started_at) VALUES ('2025-01-01 02:00:00')",
        "INSERT INTO cs_evts (vis_id, at) VALUES (1, '2025-01-01 00:00:00')",
        "INSERT INTO cs_evts (vis_id, at) VALUES (1, '2025-01-01 00:10:30')",
        "INSERT INTO cs_evts (vis_id, at) VALUES (2, '2025-01-01 01:00:00')",
    ] {
        raw::execute(sql).run().on(db).await?;
    }
    assert_eq!(guide_close_visits(db).await?, 3);
    let rows: Vec<(i64, Option<String>, Option<i64>)> = Vis::query()
        .order(Vis::id)
        .select((Vis::id, Vis::ended_at, Vis::duration_s))
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|(id, e, d): (Id<Vis>, Option<Timestamp>, Option<i64>)| {
            (*id.get(), e.map(|t| t.format("%H:%M:%S").to_string()), d)
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (1, Some("00:10:30".into()), Some(630)),
            (2, Some("01:00:00".into()), Some(0)),
            // A visit with no event: both stay NULL.
            (3, None, None),
        ]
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
        eprintln!("correlated_scalar: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE cs_evts").run().on(&db).await?;
    raw::execute("DROP TABLE cs_visits").run().on(&db).await?;
    Ok(())
}
