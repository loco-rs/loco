//! Insertallx2 seed over raw sqlx: three items (an inactive duplicate sku the partial unique index allows).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (id, sku, code, qty, active)
const ITEMS: &[(i64, &str, &str, i64, i64)] = &[
    (1, "s1", "c1", 1, 1),
    (2, "s2", "c2", 2, 1),
    (3, "s2", "c3", 3, 0),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, sku, code, qty, active) in ITEMS {
        sqlx::query("INSERT INTO items (id, sku, code, qty, active) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(sku)
            .bind(code)
            .bind(qty)
            .bind(active)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
