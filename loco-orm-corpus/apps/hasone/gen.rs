//! Deterministic hand-written seed over raw sqlx.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["accounts", "avatars"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, name) in [(1, "alpha"), (2, "beta"), (3, "gamma")] {
        sqlx::query("INSERT INTO accounts (id, name) VALUES (?,?)")
            .bind(i)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "INSERT INTO profiles (id, account_id, bio) VALUES (1, 1, 'one'), (2, 2, 'beta bio')",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO badges (id, account_id, label) VALUES (1, 1, 'x')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO notes (id, account_id, text) VALUES (1, 1, 'x')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO guards (id, account_id, text) VALUES (1, 3, 'g')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO avatars (id, profile_id, url) VALUES (1, 2, 'u2')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
