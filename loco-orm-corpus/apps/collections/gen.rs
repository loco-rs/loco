//! Deterministic seed over raw sqlx (CONVENTIONS section 1). Fixed data, no randomness.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const SHELVES: &[(i64, &str)] = &[(1, "fiction"), (2, "poetry"), (3, "empty")];
/// (id, shelf, title, pages)
const BOOKS: &[(i64, Option<i64>, &str, i32)] = &[
    (1, Some(1), "alpha", 50),
    (2, Some(1), "beta", 150),
    (3, Some(1), "gamma", 80),
    (4, Some(2), "delta", 10),
    (5, None, "loose", 5),
];
const READERS: &[(i64, &str)] = &[(1, "ann"), (2, "bob"), (3, "cat")];
/// (id, book, reader)
const LOANS: &[(i64, i64, i64)] = &[(1, 1, 1), (2, 1, 2), (3, 2, 1), (4, 3, 3)];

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
    for (id, name) in SHELVES {
        sqlx::query("INSERT INTO shelves (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, shelf, title, pages) in BOOKS {
        sqlx::query("INSERT INTO books (id, shelf_id, title, pages) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(shelf)
            .bind(title)
            .bind(pages)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name) in READERS {
        sqlx::query("INSERT INTO readers (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, book, reader) in LOANS {
        sqlx::query("INSERT INTO loans (id, book_id, reader_id) VALUES (?, ?, ?)")
            .bind(id)
            .bind(book)
            .bind(reader)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
