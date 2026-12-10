//! Querylogs seed over raw sqlx: three notes.

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, body) in [(1i64, "one"), (2, "two"), (3, "three")] {
        sqlx::query("INSERT INTO notes (id, body) VALUES (?,?)")
            .bind(id)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
