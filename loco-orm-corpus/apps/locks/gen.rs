//! Locks seed over raw sqlx. Five accounts, all at lock_version 0, and an empty entries table.
//! Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00.000000";

/// (id, owner, balance)
const ACCOUNTS: &[(i64, &str, i64)] = &[
    (1, "alice", 100),
    (2, "bob", 200),
    (3, "carol", 300),
    (4, "dave", 400),
    (5, "erin", 500),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, owner, balance) in ACCOUNTS {
        sqlx::query("INSERT INTO accounts (id, owner, balance, lock_version, created_at, updated_at) VALUES (?,?,?,0,?,?)")
            .bind(id).bind(owner).bind(balance).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
