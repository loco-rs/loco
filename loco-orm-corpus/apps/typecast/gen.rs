//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

use sqlx::{Connection, SqliteConnection};


pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    sqlx::query("INSERT INTO items (id, qty) VALUES (1, 7)")
        .execute(&mut conn)
        .await?;
    Ok(())
}
