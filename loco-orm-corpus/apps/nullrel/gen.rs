//! Nullrel seed over raw sqlx: four things.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const OLD: &str = "2026-12-01 09:00:00.000000";

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name, qty) in [(1i64, "a", 1i64), (2, "b", 2), (3, "c", 3), (4, "d", 3)] {
        sqlx::query(
            "INSERT INTO things (id, name, qty, created_at, updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(qty)
        .bind(OLD)
        .bind(OLD)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
