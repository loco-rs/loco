//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (id, name, qty, note, price) in [
        (1, "alpha", 5, Some("first"), 1.5),
        (2, "beta", 10, None, 2.25),
        (3, "bravo", 15, Some("it's"), 10.0),
        (4, "delta", 0, None, 0.0),
    ] {
        sqlx::query("INSERT INTO items (id, name, qty, note, price) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(qty)
            .bind(note)
            .bind(price)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
