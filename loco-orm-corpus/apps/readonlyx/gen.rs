//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const AUTHORS: &[(i64, &str)] = &[(1, "ann"), (2, "bob")];
/// (id, author, title, qty)
const BOOKS: &[(i64, i64, &str, i32)] =
    &[(1, 1, "alpha", 3), (2, 1, "beta", 4), (3, 2, "gamma", 5)];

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
    for (id, name) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, qty) in BOOKS {
        sqlx::query("INSERT INTO books (id, author_id, title, qty) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
