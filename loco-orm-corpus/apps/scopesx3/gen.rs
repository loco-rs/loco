//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for name in ["ann", "bob"] {
        sqlx::query("INSERT INTO authors (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (author, title, status, views, archived) in [
        (1, "p1", "published", 5, false),
        (1, "p2", "draft", 15, false),
        (1, "p3", "published", 25, true),
        (2, "p4", "published", 35, false),
        (2, "p5", "draft", 45, false),
    ] {
        sqlx::query(
            "INSERT INTO posts (author_id, title, status, views, archived) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(author)
        .bind(title)
        .bind(status)
        .bind(views)
        .bind(archived)
        .execute(&mut *tx)
        .await?;
    }
    for (post, body, approved) in [
        (1, "c1", true),
        (1, "c2", false),
        (2, "c3", true),
        (3, "c4", true),
        (4, "c5", false),
        (4, "c6", true),
    ] {
        sqlx::query("INSERT INTO comments (post_id, body, approved) VALUES (?, ?, ?)")
            .bind(post)
            .bind(body)
            .bind(approved)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
