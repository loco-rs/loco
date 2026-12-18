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
        "INSERT INTO sites (name, pages_count, created_at, updated_at) VALUES ('s1', 2, '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
        "INSERT INTO pages (site_id, title, notes_count, created_at, updated_at) VALUES (1, 'p1', 1, '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
        "INSERT INTO pages (site_id, title, notes_count, created_at, updated_at) VALUES (1, 'p2', 0, '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
        "INSERT INTO notes (page_id, body, created_at, updated_at) VALUES (1, 'n1', '2026-02-01 00:00:00.000000', '2026-02-01 00:00:00.000000')",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await
}
