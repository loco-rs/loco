//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

/// One captain with two birds, a boat and a ship.
pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for sql in [
        "INSERT INTO captains (name) VALUES ('Hook')",
        "INSERT INTO birds (name, color, captain_id) VALUES ('Polly', 'green', 1)",
        "INSERT INTO birds (name, color, captain_id) VALUES ('Kiwi', 'brown', 1)",
        "INSERT INTO boats (name, captain_id) VALUES ('Dinghy', 1)",
        "INSERT INTO ships (name, captain_id) VALUES ('Jolly', 1)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await
}
