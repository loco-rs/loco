//! Validationsx2 seed over raw sqlx: one item, so the rules have a stored row to update.

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("INSERT INTO items (id, title, status) VALUES (1, 'stored', 'ok')")
        .execute(&mut c)
        .await?;
    Ok(())
}
