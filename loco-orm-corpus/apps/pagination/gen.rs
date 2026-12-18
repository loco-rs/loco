//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). 25 rows, ids 1..25.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for i in 1..=25i64 {
        sqlx::query("INSERT INTO items (name, grp) VALUES (?, ?)")
            .bind(format!("n{i:02}"))
            .bind(i % 4)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
