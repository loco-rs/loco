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
    for (id, title) in [(1, "p1"), (2, "p2")] {
        sqlx::query("INSERT INTO posts (id, title) VALUES (?,?)")
            .bind(id)
            .bind(title)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name) in [(1, "t1"), (2, "t2"), (3, "t3")] {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
