//! asyncx2 seed over raw sqlx: three authors, nine posts.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for name in ["ann", "bob", "cy"] {
        sqlx::query("INSERT INTO authors (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (author, views, published)) in [
        (1, 10, 1),
        (1, 20, 0),
        (1, 30, 1),
        (2, 40, 1),
        (2, 50, 0),
        (2, 60, 1),
        (3, 70, 1),
        (3, 80, 0),
        (3, 90, 1),
    ]
    .iter()
    .enumerate()
    {
        sqlx::query("INSERT INTO posts (author_id, title, views, published) VALUES (?, ?, ?, ?)")
            .bind(author)
            .bind(format!("p{}", i + 1))
            .bind(views)
            .bind(published)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
