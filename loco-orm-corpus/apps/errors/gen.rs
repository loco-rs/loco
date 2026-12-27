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
    sqlx::query("INSERT INTO owners (id, name) VALUES (1, 'o1')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO posts (id, title, code, qty, owner_id, tag, small) VALUES (1, 'first', 'c1', 1, 1, 'tag', 1)")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
