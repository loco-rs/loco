//! Secrets seed over raw sqlx: two clear-text accounts (the data from before encryption). Raw sqlx cannot encrypt.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_796_860_800; // 2026-12-10T00:00:00Z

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
    for (id, name, token, tier, email, pin) in [
        (
            100i64,
            "legacy-ann",
            "tok-legacy-1",
            "basic",
            "Ann.Legacy@Example.com",
            "1111",
        ),
        (
            101,
            "legacy-ben",
            "tok-legacy-2",
            "pro",
            "ben@legacy.example",
            "2222",
        ),
    ] {
        sqlx::query(
            "INSERT INTO accounts (id, name, token, tier, email, pin) VALUES (?,?,?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(token)
        .bind(tier)
        .bind(email)
        .bind(pin)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
