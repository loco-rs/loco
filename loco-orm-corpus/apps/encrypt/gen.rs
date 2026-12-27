//! Encrypt seed over raw sqlx: two clear-text people (the data from before encryption).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_796_860_800;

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
    for (id, name, ssn, email, nick, bio) in [
        (
            100i64,
            "legacy-ann",
            "100-00-0001",
            "Ann.Legacy@Example.com",
            Some("annie"),
            "clear bio",
        ),
        (
            101,
            "legacy-ben",
            "100-00-0002",
            "ben@legacy.example",
            None,
            "another clear bio",
        ),
    ] {
        sqlx::query("INSERT INTO people (id, name, ssn, email, nick, bio) VALUES (?,?,?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(ssn)
            .bind(email)
            .bind(nick)
            .bind(bio)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
