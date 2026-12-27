//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    #[allow(clippy::type_complexity)]
    let rows: &[(&str, Option<i32>, Option<&str>, Option<&str>, Option<&str>)] = &[
        ("ann", Some(1250), Some("USD"), Some("main"), Some("paris")),
        ("bob", None, None, None, None),
        ("cat", Some(0), Some("EUR"), Some("oak"), None),
        ("dan", Some(75), None, Some("main"), Some("paris")),
    ];
    for r in rows {
        sqlx::query("INSERT INTO customers (name, balance_cents, balance_currency, address_street, address_city) VALUES (?,?,?,?,?)")
            .bind(r.0).bind(r.1).bind(r.2).bind(r.3).bind(r.4)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
