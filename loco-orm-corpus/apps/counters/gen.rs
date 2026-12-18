//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z;
//! topics are stamped 2026-02-01 so a touch shows.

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
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for title in ["alpha", "beta"] {
        sqlx::query("INSERT INTO topics (title, created_at, updated_at) VALUES (?,'2026-02-01 00:00:00.000000','2026-02-01 00:00:00.000000')")
            .bind(title)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO photos (name) VALUES ('sunrise')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
