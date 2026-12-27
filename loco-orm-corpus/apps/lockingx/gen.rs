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
    sqlx::query(
        "INSERT INTO items (id, name, balance, rev) VALUES (1,'a',10,0),(2,'b',20,0),(3,'c',30,0)",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
