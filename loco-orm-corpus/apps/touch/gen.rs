//! Touch seed over raw sqlx: two authors, one editor, two posts, one comment. Rows stamped `OLD`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const OLD: &str = "2026-12-01 09:00:00.000000";

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["editors", "posts", "comments"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "ann"), (2, "bob")] {
        sqlx::query("INSERT INTO authors (id, name, created_at, updated_at) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(OLD)
            .bind(OLD)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO editors (id, name, created_at, updated_at) VALUES (1,'ed',?,?)")
        .bind(OLD)
        .bind(OLD)
        .execute(&mut *tx)
        .await?;
    for (id, author, title) in [(1i64, 1i64, "first"), (2, 2, "second")] {
        sqlx::query("INSERT INTO posts (id, author_id, editor_id, title, created_at, updated_at) VALUES (?,?,1,?,?,?)")
            .bind(id).bind(author).bind(title).bind(OLD).bind(OLD).execute(&mut *tx).await?;
    }
    sqlx::query(
        "INSERT INTO comments (id, post_id, body, created_at, updated_at) VALUES (1,1,'hi',?,?)",
    )
    .bind(OLD)
    .bind(OLD)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
