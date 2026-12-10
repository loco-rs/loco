//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    tx.commit().await?;
    Ok(())
}
