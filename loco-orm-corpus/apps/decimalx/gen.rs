//! Decimalx seed over raw sqlx (D2804): five lines.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    // CORPUS_SEED > 1: shift the integer quantities. The decimal columns are hand-picked precision
    // edge cases and stay as they are.
    let seed: i64 = std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED"));
    if seed == 1 {
        return Ok(());
    }
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("UPDATE lines SET qty = qty + ?")
        .bind(seed.rem_euclid(7))
        .execute(&mut c)
        .await?;
    Ok(())
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name, price, rate, qty, ratio) in [
        (
            1i64,
            "a",
            Some("1.50"),
            Some("0.123456"),
            2i64,
            Some(0.5f64),
        ),
        (2, "b", Some("19.99"), Some("1234567.891234"), 3, Some(1.25)),
        (3, "c", Some("0.10"), Some("0.200000"), 10, Some(0.1)),
        (4, "d", Some("0.20"), Some("0.000001"), 1, Some(0.2)),
        (5, "e", None, None, 0, None),
    ] {
        sqlx::query("INSERT INTO lines (id, name, price, rate, qty, ratio) VALUES (?,?,?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(price)
            .bind(rate)
            .bind(qty)
            .bind(ratio)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
