//! Geodata seed over raw sqlx. Two regions per kind except peak; the PostgreSQL-only `sites` table starts empty.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (id, name, kind, population, meta)
const REGIONS: &[(i64, &str, &str, i32, &str)] = &[
    (1, "Aldburg", "city", 120000, r#"{"tier":"gold","rank":3}"#),
    (
        2,
        "Brookfield",
        "city",
        45000,
        r#"{"tier":"silver","rank":2}"#,
    ),
    (3, "Cedar Park", "park", 0, r#"{"tier":"gold","rank":1}"#),
    (4, "Dunmere", "lake", 300, r#"{"tier":"bronze","rank":5}"#),
    (5, "Eagle Crag", "peak", 12, r#"{"tier":"silver","rank":4}"#),
    (6, "Fairhaven", "city", 8000, r#"{"rank":2}"#),
    (7, "Gull Bay", "lake", 1, r#"{"n":1e2}"#),
    (8, "Heron Bay", "lake", 2, r#"{"dup":"first","dup":"last"}"#),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name, kind, pop, meta) in REGIONS {
        sqlx::query("INSERT INTO regions (id, name, kind, pop, meta) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(kind)
            .bind(pop)
            .bind(meta)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
