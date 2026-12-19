//! Deterministic hand-written seed over raw sqlx. NOW is 2026-03-01 12:00:00Z.
//! Captain 1 `hook` has a ship and two birds (polly, kiwi).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for sql in [
        "INSERT INTO captains (name) VALUES ('hook')",
        "INSERT INTO ships (name, captain_id) VALUES ('jolly', 1)",
        "INSERT INTO birds (name, color, captain_id) VALUES ('polly', 'green', 1), ('kiwi', 'brown', 1)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await
}
