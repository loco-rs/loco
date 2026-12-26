//! Findersx2 seed over raw sqlx: six items.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (id, name, grp, qty)
const ITEMS: &[(i64, &str, i64, i64)] = &[
    (1, "ant", 1, 10),
    (2, "bee", 1, 20),
    (3, "cat", 2, 30),
    (4, "dog", 2, 40),
    (5, "eel", 3, 50),
    (6, "fox", 3, 60),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name, grp, qty) in ITEMS {
        sqlx::query("INSERT INTO items (id, name, grp, qty) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(grp)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
