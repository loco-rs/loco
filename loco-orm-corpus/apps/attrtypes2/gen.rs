//! Attrtypes2 seed over raw sqlx (D2803): three things.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, price, flag, born, cfg) in [
        (
            1i64,
            Some("12.34"),
            Some(true),
            Some("2026-01-15"),
            Some(r#"{"a":1,"b":[1,2]}"#),
        ),
        (2, Some("0.50"), Some(false), None, Some("not json")),
        (3, None, None, Some("2026-02-01"), None),
    ] {
        sqlx::query("INSERT INTO things (id, price, flag, born, cfg) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(price)
            .bind(flag)
            .bind(born)
            .bind(cfg)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
