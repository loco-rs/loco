//! Asyncq seed over raw sqlx: twelve posts.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (id, author, title, views, published)
const POSTS: &[(i64, i64, &str, i64, i64)] = &[
    (1, 1, "Alpha", 10, 1),
    (2, 1, "Bravo", 20, 0),
    (3, 2, "Charlie", 30, 1),
    (4, 2, "Delta", 40, 1),
    (5, 3, "Echo", 50, 0),
    (6, 3, "Foxtrot", 60, 1),
    (7, 1, "Golf", 70, 1),
    (8, 2, "Hotel", 80, 0),
    (9, 3, "India", 90, 1),
    (10, 1, "Juliet", 100, 1),
    (11, 2, "Kilo", 110, 0),
    (12, 3, "Lima", 120, 1),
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
    for (id, author, title, views, published) in POSTS {
        sqlx::query(
            "INSERT INTO posts (id, author_id, title, views, published) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(author)
        .bind(title)
        .bind(views)
        .bind(published)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
