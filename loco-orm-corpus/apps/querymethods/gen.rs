//! Querymethods seed over raw sqlx: three authors, ten books. NULLs in `format` and `rating`, mixed-case titles,
//! `position` shuffled against `id` (the model's implicit order column).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const AUTHORS: &[(i64, &str)] = &[(1, "Ann"), (2, "bob"), (3, "Cleo")];

/// (id, author, title, format, rating, status, position)
type BookRow = (
    i64,
    i64,
    &'static str,
    Option<&'static str>,
    Option<i64>,
    &'static str,
    i64,
);
const BOOKS: &[BookRow] = &[
    (1, 1, "alpha", Some("ebook"), Some(5), "draft", 4),
    (2, 1, "Bravo", None, Some(3), "published", 9),
    (3, 2, "charlie", Some("paperback"), None, "published", 1),
    (4, 2, "Delta", Some("hardcover"), Some(4), "archived", 7),
    (5, 3, "echo", None, None, "draft", 10),
    (6, 3, "Foxtrot", Some("ebook"), Some(1), "published", 2),
    (7, 1, "golf", Some("paperback"), Some(5), "archived", 6),
    (8, 2, "Hotel", None, Some(2), "draft", 3),
    (9, 3, "india", Some("hardcover"), None, "published", 8),
    (10, 1, "Juliet", Some("ebook"), Some(3), "archived", 5),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, format, rating, status, position) in BOOKS {
        sqlx::query("INSERT INTO books (id, author_id, title, format, rating, status, position) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(author).bind(title).bind(format).bind(rating).bind(status).bind(position)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
