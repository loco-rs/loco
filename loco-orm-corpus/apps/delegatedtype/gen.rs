//! Deterministic hand-written seed over raw sqlx. NOW is 2026-03-01 12:00:00Z.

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
    for sql in [
        "INSERT INTO messages (subject) VALUES ('hello'), ('bye')",
        "INSERT INTO comments (body) VALUES ('nice')",
        "INSERT INTO posts (title) VALUES ('a post')",
        "INSERT INTO receipts (entryable_type, entryable_id) VALUES ('Message', 2), ('Comment', 1)",
        "INSERT INTO entries (entryable_type, entryable_id) VALUES ('Message', 1), ('Comment', 1), ('Message', 2), ('Post', 1)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await
}
