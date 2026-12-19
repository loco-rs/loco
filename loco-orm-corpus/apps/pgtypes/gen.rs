//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1): three devices. Every
//! PostgreSQL-only table starts empty; the steps write them.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    for (id, name) in [(1, "alpha"), (2, "beta"), (3, "gamma")] {
        sqlx::query("INSERT INTO devices (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut c)
            .await?;
    }
    Ok(())
}
