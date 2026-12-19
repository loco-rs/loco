//! `loco_orm::sql::date_trunc` (D944): a timestamp cut to the start of its hour, day, month or
//! year; `date_trunc` on PostgreSQL, `strftime` on SQLite. SQLite always; Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` "Truncate a timestamp" is `guide_date_trunc`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{count, date_trunc, TruncUnit};

#[model(table_name = "dt_hits")]
pub struct Hit {
    pub id: Id<Hit>,
    pub at: Timestamp,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE dt_hits (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS dt_hits",
    "CREATE TABLE dt_hits (id bigserial PRIMARY KEY, at timestamptz NOT NULL)",
];

/// `Hit.group("date_trunc('hour', at)").count`, typed.
async fn guide_date_trunc(db: &Db) -> Result<Vec<(String, i64)>> {
    let rows: Vec<(Timestamp, i64)> = Hit::query()
        .group(date_trunc(TruncUnit::Hour, Hit::at))
        .select((date_trunc(TruncUnit::Hour, Hit::at), count()))
        .order(date_trunc(TruncUnit::Hour, Hit::at))
        .all()
        .on(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(h, n)| (h.format("%Y-%m-%dT%H:%M:%S").to_string(), n))
        .collect())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for at in [
        "2024-12-31 23:05:00",
        "2024-12-31 23:59:59",
        "2025-01-01 00:00:00",
        "2025-01-01 00:30:00",
        "2025-02-15 10:00:00",
    ] {
        raw::execute(&format!("INSERT INTO dt_hits (at) VALUES ('{at}')"))
            .run()
            .on(db)
            .await?;
    }
    assert_eq!(
        guide_date_trunc(db).await?,
        vec![
            ("2024-12-31T23:00:00".to_string(), 2),
            ("2025-01-01T00:00:00".to_string(), 2),
            ("2025-02-15T10:00:00".to_string(), 1),
        ]
    );
    for (unit, expected) in [
        (
            TruncUnit::Day,
            vec![
                "2024-12-31T00:00:00",
                "2025-01-01T00:00:00",
                "2025-02-15T00:00:00",
            ],
        ),
        (
            TruncUnit::Month,
            vec![
                "2024-12-01T00:00:00",
                "2025-01-01T00:00:00",
                "2025-02-01T00:00:00",
            ],
        ),
        (
            TruncUnit::Year,
            vec!["2024-01-01T00:00:00", "2025-01-01T00:00:00"],
        ),
    ] {
        let got: Vec<Timestamp> = Hit::query()
            .select(date_trunc(unit, Hit::at))
            .distinct()
            .order(date_trunc(unit, Hit::at))
            .all()
            .on(db)
            .await?;
        let got: Vec<String> = got
            .iter()
            .map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string())
            .collect();
        assert_eq!(got, expected, "{unit:?}");
    }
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
        eprintln!("date_trunc: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE dt_hits").run().on(&db).await?;
    Ok(())
}
