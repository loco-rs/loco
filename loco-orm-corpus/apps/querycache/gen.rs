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
    for (id, name, qty) in [(1, "a", 1), (2, "b", 2), (3, "c", 3)] {
        sqlx::query("INSERT INTO items (id, code, qty, secret) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(qty)
            .bind(format!("s{id}"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
