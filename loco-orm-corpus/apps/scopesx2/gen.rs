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
    for (id, name) in [(1, "ann"), (2, "bob"), (3, "cy")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, status, position, price) in [
        (1, 1, "a", "draft", 3, 5),
        (2, 1, "b", "published", 1, 12),
        (3, 1, "c", "published", 2, 8),
        (4, 2, "d", "draft", 2, 3),
        (5, 2, "e", "published", 1, 20),
        (6, 2, "f", "published", 3, 9),
    ] {
        sqlx::query("INSERT INTO posts (id, author_id, title, status, position, price) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(author).bind(title).bind(status).bind(position).bind(price)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
