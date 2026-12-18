//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const POSTS: &[(&str, i32)] = &[("alpha", 0), ("beta", 1), ("gamma", 2)];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (title, hits) in POSTS {
        sqlx::query("INSERT INTO posts (title, hits, created_at, updated_at) VALUES (?,?,'2026-02-01 00:00:00.000000','2026-02-01 00:00:00.000000')")
            .bind(title)
            .bind(hits)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
