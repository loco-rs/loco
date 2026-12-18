//! Seed: two entries stamped at the base time.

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
    for (id, title) in [(1, "first"), (2, "second")] {
        sqlx::query(
            "INSERT INTO entries (id, title, hits, created_at, updated_at, created_on, updated_on) \
             VALUES (?, ?, 0, '2026-02-01 08:00:00.000000', '2026-02-01 08:00:00.000000', '2026-02-01', '2026-02-01')",
        )
        .bind(id)
        .bind(title)
        .execute(&mut c)
        .await?;
    }
    Ok(())
}
