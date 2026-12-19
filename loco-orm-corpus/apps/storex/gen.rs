//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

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
    let mut tx = c.begin().await?;
    sqlx::query("INSERT INTO accounts (name, settings, options, extras) VALUES ('seeded', '{\"color\":\"red\",\"size\":\"L\"}', '{\"language\":\"fr\",\"sound\":true}', '{\"a\":1,\"b\":\"x\"}')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO accounts (name) VALUES ('blank')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
