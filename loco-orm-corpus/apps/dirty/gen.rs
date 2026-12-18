//! Dirty seed over raw sqlx: three gadgets stamped `OLD`.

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
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name, color, legs, price, tags, born, active) in [
        (
            1i64,
            Some("hen"),
            "brown",
            2i64,
            "1.50",
            Some(r#"{"a":1}"#),
            Some("2020-05-01"),
            true,
        ),
        (2, Some("cat"), "grey", 4, "20.00", None, None, false),
        (
            3,
            None,
            "green",
            2,
            "0.00",
            Some("[1,2]"),
            Some("2019-01-31"),
            true,
        ),
    ] {
        sqlx::query("INSERT INTO gadgets (id, name, color, legs, price, tags, born, active, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(name).bind(color).bind(legs).bind(price).bind(tags).bind(born).bind(active).bind(OLD).bind(OLD)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
