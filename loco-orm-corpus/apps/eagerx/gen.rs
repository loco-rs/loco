//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (id, name) in [(1, "a"), (2, "b"), (3, "c"), (4, "d"), (5, "e")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, status) in [
        (1, 1, "p-z", "published"),
        (2, 1, "p-m", "draft"),
        (3, 1, "p-a", "published"),
        (4, 2, "q-y", "draft"),
        (5, 2, "q-b", "published"),
        (6, 4, "r-x", "draft"),
        (7, 5, "s-c", "published"),
        (8, 5, "s-d", "published"),
    ] {
        sqlx::query("INSERT INTO posts (id, author_id, title, status) VALUES (?,?,?,?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .bind(status)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
