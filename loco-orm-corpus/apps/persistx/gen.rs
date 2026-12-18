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
    let ts = "2026-02-01 00:00:00.000000";
    for (title, published, views, score) in [
        ("alpha", false, None, 0),
        ("beta", true, Some(5), 10),
        ("gamma", false, Some(2), 0),
    ] {
        sqlx::query("INSERT INTO posts (title, published, views, score, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(title)
            .bind(published)
            .bind(views)
            .bind(score)
            .bind(ts)
            .bind(ts)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
