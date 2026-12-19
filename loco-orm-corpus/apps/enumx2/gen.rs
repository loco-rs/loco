//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

#[allow(clippy::type_complexity)]
const ROWS: &[(
    &str,
    Option<i32>,
    Option<&str>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<&str>,
)] = &[
    (
        "alpha",
        Some(0),
        Some("article"),
        Some(0),
        Some(0),
        Some(0),
        Some(0),
        Some(0),
        Some(0),
        Some("happy"),
    ),
    (
        "beta",
        Some(1),
        Some("note"),
        Some(1),
        Some(1),
        Some(1),
        Some(1),
        Some(1),
        Some(1),
        Some("sad"),
    ),
    (
        "gamma",
        Some(2),
        None,
        Some(1),
        Some(0),
        Some(0),
        Some(0),
        Some(0),
        Some(2),
        Some("calm"),
    ),
    (
        "delta",
        Some(1),
        Some("memo"),
        Some(0),
        Some(1),
        Some(1),
        Some(1),
        Some(1),
        Some(0),
        None,
    ),
    (
        "epsilon",
        None,
        Some("article"),
        None,
        None,
        None,
        None,
        None,
        None,
        Some("sad"),
    ),
    (
        "zeta",
        Some(0),
        Some("note"),
        Some(1),
        Some(0),
        Some(1),
        Some(0),
        Some(1),
        Some(1),
        Some("happy"),
    ),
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
    for r in ROWS {
        sqlx::query("INSERT INTO posts (title, state, kind, level, tier, stage, grade, visibility, review, mood) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(r.0).bind(r.1).bind(r.2).bind(r.3).bind(r.4).bind(r.5).bind(r.6).bind(r.7).bind(r.8).bind(r.9)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
