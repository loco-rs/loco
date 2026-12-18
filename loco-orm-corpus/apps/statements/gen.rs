//! Statements seed over raw sqlx: five widgets.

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
    for (id, name, qty) in [
        (1i64, "w1", 1i64),
        (2, "w2", 2),
        (3, "w3", 3),
        (4, "w4", 4),
        (5, "o'brien", 5),
    ] {
        sqlx::query(
            "INSERT INTO widgets (id, name, qty, created_at, updated_at) VALUES (?,?,?,?,?)",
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
