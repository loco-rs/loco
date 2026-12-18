//! Countersx2 seed over raw sqlx. NOW is 2026-03-01 12:00:00Z; every row is stamped 2026-02-01 so a touch shows.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const SEED: &str = "2026-02-01 00:00:00.000000";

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
    for (id, name, posts) in [(1i64, "Ann", 2i32), (2, "Bo", 1)] {
        sqlx::query("INSERT INTO authors (id, name, posts_count, created_at, updated_at) VALUES (?,?,?,?,?)")
            .bind(id).bind(name).bind(posts).bind(SEED).bind(SEED).execute(&mut *tx).await?;
    }
    // (id, author, title, comments_count, post_tags_count)
    for (id, author, title, comments, tags) in [
        (1i64, Some(1i64), "P1", 2i32, 2i32),
        (2, Some(1), "P2", 1, 1),
        (3, Some(2), "P3", 0, 0),
        (4, None, "P4", 0, 0),
    ] {
        sqlx::query("INSERT INTO posts (id, author_id, title, comments_count, post_tags_count, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(author).bind(title).bind(comments).bind(tags).bind(SEED).bind(SEED).execute(&mut *tx).await?;
    }
    for (id, post, body) in [(1i64, 1i64, "c1"), (2, 1, "c2"), (3, 2, "c3")] {
        sqlx::query("INSERT INTO comments (id, post_id, body) VALUES (?,?,?)")
            .bind(id)
            .bind(post)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    for (id, label) in [(1i64, "t1"), (2, "t2"), (3, "t3")] {
        sqlx::query("INSERT INTO tags (id, label) VALUES (?,?)")
            .bind(id)
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    for (id, post, tag) in [(1i64, 1i64, 1i64), (2, 1, 2), (3, 2, 1)] {
        sqlx::query("INSERT INTO post_tags (id, post_id, tag_id) VALUES (?,?,?)")
            .bind(id)
            .bind(post)
            .bind(tag)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
