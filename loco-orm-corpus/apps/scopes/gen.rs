//! Scopes seed over raw sqlx: three authors and ten articles (two soft-deleted).
//! Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00.000000";

const AUTHORS: &[(i64, &str)] = &[(1, "ada"), (2, "bob"), (3, "cy")];

/// (id, author, title, status, views, deleted)
const ARTICLES: &[(i64, i64, &str, &str, i64, i64)] = &[
    (1, 1, "Alpha", "published", 150, 0),
    (2, 1, "Bravo", "draft", 20, 0),
    (3, 1, "Charlie", "published", 90, 1),
    (4, 2, "Delta", "published", 300, 0),
    (5, 2, "Echo", "archived", 5, 0),
    (6, 2, "Foxtrot", "draft", 70, 1),
    (7, 3, "Golf", "published", 120, 0),
    (8, 3, "Hotel", "draft", 10, 0),
    (9, 1, "India", "published", 500, 0),
    (10, 2, "Juliet", "archived", 40, 0),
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
    for (id, name) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, status, views, deleted) in ARTICLES {
        sqlx::query("INSERT INTO articles (id, author_id, title, status, views, deleted, created_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(author).bind(title).bind(status).bind(views).bind(deleted).bind(NOW)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
