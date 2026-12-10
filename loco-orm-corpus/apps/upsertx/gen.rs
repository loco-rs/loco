//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    sqlx::query("INSERT INTO items (id, sku, name, qty, price, note) VALUES (1,'a','alpha',1,1.5,'n1'),(2,'b','beta',2,2.5,NULL),(3,'c','gamma',3,3.5,'n3')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
