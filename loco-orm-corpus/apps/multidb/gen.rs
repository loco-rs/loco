//! Multidb seed over raw sqlx: the primary has three widgets (the replica, made by the run, is two behind).

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "a"), (2, "b"), (3, "c")] {
        sqlx::query("INSERT INTO widgets (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
