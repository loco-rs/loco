//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const OLD: &str = "2026-01-01 00:00:00.000000";

/// (id, name, kind, balance)
const ACCOUNTS: &[(i64, &str, &str, i32)] = &[
    (1, "ann", "vip", 100),
    (2, "bob", "std", 50),
    (3, "cat", "vip", 20),
    (4, "dan", "std", 80),
    (5, "eve", "std", 10),
    (6, "fay", "vip", 70),
];
/// (id, account, total, status)
const ORDERS: &[(i64, i64, i32, &str)] = &[
    (1, 1, 10, "new"),
    (2, 1, 20, "new"),
    (3, 2, 30, "new"),
    (4, 3, 40, "paid"),
    (5, 4, 50, "new"),
    (6, 6, 60, "paid"),
    (7, 6, 70, "new"),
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
    for (id, name, kind, balance) in ACCOUNTS {
        sqlx::query("INSERT INTO accounts (id, name, kind, balance, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(id).bind(name).bind(kind).bind(balance).bind(OLD).bind(OLD).execute(&mut *tx).await?;
    }
    for (id, account, total, status) in ORDERS {
        sqlx::query(
            "INSERT INTO orders (id, account_id, total, status, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(account)
        .bind(total)
        .bind(status)
        .bind(OLD)
        .execute(&mut *tx)
        .await?;
    }
    for id in 1..=3i64 {
        sqlx::query(
            "INSERT INTO topics (id, replies_count, views, updated_at) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(id * 2)
        .bind(id * 10)
        .bind(OLD)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
