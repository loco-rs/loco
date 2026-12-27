//! Storedproc seed over raw sqlx: three authors, nine posts, a six-node category tree.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const AUTHORS: &[(i64, &str)] = &[(1, "Ann"), (2, "Bob"), (3, "Cleo")];
/// (id, author, title, status, views)
const POSTS: &[(i64, i64, &str, &str, i64)] = &[
    (1, 1, "a1", "published", 150),
    (2, 1, "a2", "draft", 20),
    (3, 1, "a3", "published", 80),
    (4, 2, "b1", "published", 300),
    (5, 2, "b2", "archived", 40),
    (6, 3, "c1", "published", 10),
    (7, 3, "c2", "draft", 120),
    (8, 3, "c3", "published", 100),
    (9, 2, "b3", "published", 55),
];
/// (id, name, parent)
const CATEGORIES: &[(i64, &str, Option<i64>)] = &[
    (1, "root", None),
    (2, "a", Some(1)),
    (3, "b", Some(1)),
    (4, "a1", Some(2)),
    (5, "a2", Some(2)),
    (6, "a1x", Some(4)),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, status, views) in POSTS {
        sqlx::query("INSERT INTO posts (id, author_id, title, status, views) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .bind(status)
            .bind(views)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, parent) in CATEGORIES {
        sqlx::query("INSERT INTO categories (id, name, parent_id) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(parent)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
