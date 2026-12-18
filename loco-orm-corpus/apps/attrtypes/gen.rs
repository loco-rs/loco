//! Attrtypes seed over raw sqlx: five items. `price` holds cents, `tags` a comma list, `code` any case.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (id, price, tags, weight, code)
const ITEMS: &[(i64, i64, &str, Option<f64>, &str)] = &[
    (1, 1234, "a,b", Some(1.9), "abc"),
    (2, 500, "", None, "Def"),
    (3, 0, "x", Some(3.0), "ghi"),
    (4, 99, "a,b,c", Some(0.5), "JKL"),
    (5, 1234, "b", Some(2.5), "abc"),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, price, tags, weight, code) in ITEMS {
        sqlx::query("INSERT INTO items (id, price, tags, weight, code) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(price)
            .bind(tags)
            .bind(weight)
            .bind(code)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
