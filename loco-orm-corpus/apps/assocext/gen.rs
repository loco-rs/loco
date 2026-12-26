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
    for (id, name, threshold) in [(1, "ann", 5), (2, "bob", 50), (3, "cy", 0)] {
        sqlx::query("INSERT INTO authors (id, name, threshold) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(threshold)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, status, views) in [
        (1, 1, "p1", "draft", 3),
        (2, 1, "p2", "published", 10),
        (3, 1, "p3", "published", 7),
        (4, 1, "p4", "draft", 6),
        (5, 2, "p5", "published", 60),
        (6, 2, "p6", "draft", 100),
    ] {
        sqlx::query("INSERT INTO posts (id, author_id, title, status, views) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .bind(status)
            .bind(views)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
