//! Deterministic hand-written seed over raw sqlx: 2 authors, 4 books, 4 reviews, 2 tags.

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
    for (i, name) in [(1, "a0"), (2, "a1")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(i)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (i, author, title) in [(1, 1, "b00"), (2, 1, "b01"), (3, 2, "b10"), (4, 2, "b11")] {
        sqlx::query("INSERT INTO books (id, author_id, title) VALUES (?,?,?)")
            .bind(i)
            .bind(author)
            .bind(title)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO reviews (id, book_id, body) VALUES (?,?,?)")
            .bind(i)
            .bind(i)
            .bind("r")
            .execute(&mut *tx)
            .await?;
    }
    for (i, label) in [(1, "t0"), (2, "t1")] {
        sqlx::query("INSERT INTO tags (id, label) VALUES (?,?)")
            .bind(i)
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
