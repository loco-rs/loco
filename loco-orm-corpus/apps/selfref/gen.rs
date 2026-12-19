//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["categories", "users"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    // id, name, parent, children_count
    for (id, name, parent, count) in [
        (1, "A", None, 2),
        (2, "A1", Some(1), 2),
        (3, "A2", Some(1), 1),
        (4, "A1a", Some(2), 1),
        (5, "A1b", Some(2), 0),
        (6, "A2a", Some(3), 0),
        (7, "A1a1", Some(4), 0),
        (8, "B", None, 0),
    ] {
        sqlx::query(
            "INSERT INTO categories (id, name, parent_id, children_count) VALUES (?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(parent)
        .bind(count)
        .execute(&mut *tx)
        .await?;
    }
    for id in 1..=4 {
        sqlx::query("INSERT INTO users (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(format!("u{id}"))
            .execute(&mut *tx)
            .await?;
    }
    for (id, follower, followed) in [(1, 1, 2), (2, 1, 3), (3, 2, 1), (4, 3, 1), (5, 4, 1)] {
        sqlx::query("INSERT INTO follows (id, follower_id, followed_id) VALUES (?,?,?)")
            .bind(id)
            .bind(follower)
            .bind(followed)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
