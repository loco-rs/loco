//! Tokens seed: an empty `users` table (every step creates the users it needs).

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    Ok(())
}
