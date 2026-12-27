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
    for (id, name, qty) in [(1, "bolt", 10), (2, "nut", 20), (3, "washer", 0)] {
        sqlx::query("INSERT INTO items (id, name, qty) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, secret) in [(1, "old", "s1"), (2, "older", "s2")] {
        sqlx::query("INSERT INTO legacies (id, name, secret) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(secret)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
