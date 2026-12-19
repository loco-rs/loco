//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

/// (id, title, pages): two books share a title.
const BOOKS: &[(i64, &str, i32)] = &[
    (1, "delta", 40),
    (2, "alpha", 10),
    (3, "charlie", 30),
    (4, "bravo", 20),
    (5, "alpha", 50),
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
    for (id, title, pages) in BOOKS {
        sqlx::query("INSERT INTO books (id, title, pages) VALUES (?, ?, ?)")
            .bind(id)
            .bind(title)
            .bind(pages)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
