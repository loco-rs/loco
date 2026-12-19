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
    for (id, name) in [(1, "ann"), (2, "bob")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title) in [(1, 1, "p1"), (2, 1, "p2"), (3, 1, "p3"), (4, 2, "p4")] {
        sqlx::query("INSERT INTO posts (id, author_id, title) VALUES (?,?,?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
