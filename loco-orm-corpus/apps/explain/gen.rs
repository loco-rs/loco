//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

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
    for name in ["ann", "bob", "cy"] {
        sqlx::query("INSERT INTO authors (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (author, title) in [(1, "a"), (1, "b"), (2, "c"), (2, "d"), (2, "e")] {
        sqlx::query("INSERT INTO posts (author_id, title, likes) VALUES (?,?,?)")
            .bind(author)
            .bind(title)
            .bind(author * 2)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
