//! Deterministic hand-written seed over raw sqlx.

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
    for (i, name) in [(1, "Ann"), (2, "Bob")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(i)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (i, author, title, year) in [
        (1, 1, "Old", 1990),
        (2, 1, "New", 2010),
        (3, 2, "Newer", 2020),
        (4, 2, "Ancient", 1980),
    ] {
        sqlx::query("INSERT INTO books (id, author_id, title, year) VALUES (?,?,?,?)")
            .bind(i)
            .bind(author)
            .bind(title)
            .bind(year)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO profiles (id, author_id, bio) VALUES (1, 1, 'writes')")
        .execute(&mut *tx)
        .await?;
    for (i, ty, sid, body) in [
        (1, "Author", 1, "n1"),
        (2, "Author", 1, "n2"),
        (3, "Author", 2, "n3"),
        (4, "Book", 1, "n4"),
    ] {
        sqlx::query("INSERT INTO notes (id, subject_type, subject_id, body) VALUES (?,?,?,?)")
            .bind(i)
            .bind(ty)
            .bind(sid)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
