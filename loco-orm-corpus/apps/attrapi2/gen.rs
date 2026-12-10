//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    sqlx::query(
        "INSERT INTO docs (id, title, body, qty) VALUES (1, 'one', NULL, 1), (2, 'two', 'b2', 2)",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
