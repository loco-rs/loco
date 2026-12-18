//! Polymorphicx3 seed over raw sqlx: users, posts, pages and comments by users on either.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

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
    for (id, name) in [(1i64, "ann"), (2, "bob"), (3, "cy")] {
        sqlx::query("INSERT INTO users (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, title) in [(1i64, "p1"), (2, "p2")] {
        sqlx::query("INSERT INTO posts (id, title) VALUES (?,?)")
            .bind(id)
            .bind(title)
            .execute(&mut *tx)
            .await?;
    }
    for (id, title) in [(1i64, "g1")] {
        sqlx::query("INSERT INTO pages (id, title) VALUES (?,?)")
            .bind(id)
            .bind(title)
            .execute(&mut *tx)
            .await?;
    }
    // (id, kind, ref, user, body)
    for (id, kind, r, user, body) in [
        (1i64, "Post", 1i64, 1i64, "first"),
        (2, "Post", 1, 2, "second"),
        (3, "Post", 1, 1, "again"),
        (4, "Post", 2, 3, "other"),
        (5, "Doc", 1, 2, "on page"),
    ] {
        sqlx::query(
            "INSERT INTO comments (id, holder_kind, holder_ref, user_id, body) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(kind)
        .bind(r)
        .bind(user)
        .bind(body)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
