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
        "INSERT INTO accounts (id, email, deleted) VALUES (1,'a@x',0),(2,'b@x',0),(3,'b@x',1)",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO people (id, email) VALUES (1,'Ann@x')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
