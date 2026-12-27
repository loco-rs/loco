//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

/// Four yards, each with one child in every relation that applies.
pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for name in ["plain", "locked", "docked", "empty"] {
        sqlx::query("INSERT INTO yards (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (table, yards) in [
        ("sheds", [1]),
        ("bins", [1]),
        ("tags", [1]),
        ("locks", [2]),
        ("docks", [3]),
        ("pegs", [4]),
    ] {
        for y in yards {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO {table} (name, yard_id) VALUES ('{table}-{y}', ?)"
            )))
            .bind(y)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await
}
