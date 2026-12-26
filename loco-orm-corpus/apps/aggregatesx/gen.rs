//! Aggregatesx seed over raw sqlx: eight entries, with NULL quantities and labels.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await?;
    // CORPUS_SEED > 1: shift the integer quantities. The decimal columns are hand-picked precision
    // edge cases and stay as they are.
    let seed: i64 = std::env::var("CORPUS_SEED").map_or(1, |s| s.parse().expect("CORPUS_SEED"));
    if seed == 1 {
        return Ok(());
    }
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("UPDATE entries SET qty = qty + ? WHERE qty IS NOT NULL")
        .bind(seed.rem_euclid(7))
        .execute(&mut c)
        .await?;
    Ok(())
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    // (id, grp, sub, qty, price, ratio, born, label)
    type SaleRow = (
        i64,
        &'static str,
        &'static str,
        Option<i64>,
        &'static str,
        f64,
        &'static str,
        Option<&'static str>,
    );
    let rows: [SaleRow; 8] = [
        (1, "a", "x", Some(10), "1.50", 0.5, "2026-01-01", Some("p")),
        (2, "a", "x", Some(20), "2.25", 1.5, "2026-01-02", Some("q")),
        (3, "a", "y", None, "3.00", 2.5, "2026-01-03", None),
        (4, "b", "x", Some(5), "10.00", 0.25, "2026-02-01", Some("p")),
        (5, "b", "y", Some(5), "0.05", 0.75, "2026-02-01", Some("p")),
        (6, "b", "y", Some(15), "7.75", 3.5, "2026-02-15", Some("r")),
        (7, "c", "x", None, "100.00", 9.5, "2025-12-31", None),
        (8, "c", "y", Some(1), "0.01", 0.125, "2025-12-31", Some("q")),
    ];
    for (id, grp, sub, qty, price, ratio, born, label) in rows {
        sqlx::query("INSERT INTO entries (id, grp, sub, qty, price, ratio, born, label) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(grp).bind(sub).bind(qty).bind(price).bind(ratio).bind(born).bind(label)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
