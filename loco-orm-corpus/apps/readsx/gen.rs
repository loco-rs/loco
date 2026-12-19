//! Deterministic hand-written seed over raw sqlx: 4 authors, 12 books.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const AUTHORS: [(i64, &str, &str); 4] = [
    (1, "ada", "uk"),
    (2, "bo", "us"),
    (3, "cy", "us"),
    (4, "di", "fr"),
];

// (id, author, title, genre, pages, price_cents)
const BOOKS: [(i64, i64, &str, &str, i32, i32); 12] = [
    (1, 1, "alpha", "sci", 120, 1500),
    (2, 1, "beta", "sci", 340, 2500),
    (3, 1, "gamma", "history", 210, 1800),
    (4, 2, "delta", "sci", 90, 900),
    (5, 2, "epsilon", "poetry", 60, 700),
    (6, 2, "zeta", "history", 480, 3200),
    (7, 3, "eta", "poetry", 75, 800),
    (8, 3, "theta", "poetry", 130, 1100),
    (9, 3, "iota", "sci", 300, 2300),
    (10, 4, "kappa", "history", 220, 1900),
    (11, 4, "lambda", "sci", 150, 1400),
    (12, 4, "mu", "fiction", 410, 2700),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name, country) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name, country) VALUES (?, ?, ?)")
            .bind(id)
            .bind(name)
            .bind(country)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, genre, pages, cents) in BOOKS {
        sqlx::query(
            "INSERT INTO books (id, author_id, title, genre, pages, price_cents) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(author)
        .bind(title)
        .bind(genre)
        .bind(pages)
        .bind(cents)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
