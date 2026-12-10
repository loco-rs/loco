//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (id, name, qty) in [(1, "a", 1), (2, "b", 2), (3, "c", 3)] {
        sqlx::query("INSERT INTO items (id, code, qty, secret) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(qty)
            .bind(format!("s{id}"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
