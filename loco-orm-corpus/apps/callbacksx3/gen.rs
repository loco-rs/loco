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
    for sql in [
        "INSERT INTO publishers (name, created_at, updated_at) VALUES ('press', '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
        "INSERT INTO authors (name, publisher_id, created_at, updated_at) VALUES ('ann', 1, '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
        "INSERT INTO books (author_id, title, created_at, updated_at) VALUES (1, 'first', '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await
}
