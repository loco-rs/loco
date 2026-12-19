//! Seed: three parts.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    for (id, sku, code, name, qty, price) in [
        (1, "p1", "c1", "widget", 10, 100),
        (2, "p2", "c2", "gadget", 20, 200),
        (3, "p3", "c3", "doohickey", 30, 300),
    ] {
        sqlx::query(
            "INSERT INTO parts (id, sku, code, name, qty, price) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(sku)
        .bind(code)
        .bind(name)
        .bind(qty)
        .bind(price)
        .execute(&mut c)
        .await?;
    }
    Ok(())
}
