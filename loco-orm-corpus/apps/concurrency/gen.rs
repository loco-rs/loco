//! Deterministic hand-written seed over raw sqlx.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const EARLIER: &str = "2026-02-01 10:00:00.000000";

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, owner, balance) in [
        (1, "ada", 100),
        (2, "bob", 50),
        (3, "cy", 0),
        (4, "di", 0),
        (5, "ed", 0),
        (6, "fay", 0),
    ] {
        sqlx::query("INSERT INTO accounts (id, owner, balance, hits, lock_version, created_at, updated_at) VALUES (?,?,?,0,0,?,?)")
            .bind(id).bind(owner).bind(balance).bind(EARLIER).bind(EARLIER).execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO settings (id, name, hits) VALUES (1, 'existing', 5)")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
