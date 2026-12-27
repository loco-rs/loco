//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). 25 rows, ids 1..25.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    // CORPUS_SEED > 1: same 25 rows (P03 asserts the count), group assignment shifted by the seed.
    let seed: i64 = std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED"));
    if seed == 1 {
        return Ok(());
    }
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("UPDATE items SET grp = ((id * ?) + (id / 3)) % 4")
        .bind(seed)
        .execute(&mut c)
        .await?;
    Ok(())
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
