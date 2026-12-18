//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const NOW: &str = "2026-03-01 12:00:00.000000";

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
    for sql in [
        "INSERT INTO lines (id, name, qty, note) VALUES (1, 'bolt', 12, 'zinc'), (2, 'nut', 0, NULL)",
        "INSERT INTO samples (id, label, big, ratio, amount, born_on, seen_at, flag) VALUES \
         (1, 'full', 9007199254740993, 1.5, 12.50, '2026-03-01', '2026-03-01 12:00:00.000000', 1), \
         (2, 'empty', 0, 2.0, NULL, '1999-12-31', '2026-03-01 12:00:00.000000', 0)",
        "INSERT INTO writers (id, name, joined) VALUES (1, 'ada', '2026-03-01 12:00:00.000000'), (2, 'bo', '2026-03-01 12:00:00.000000')",
        "INSERT INTO bios (id, writer_id, site, motto) VALUES (1, 1, 'ada.example', 'Be kind')",
        "INSERT INTO entries (id, writer_id, title, body) VALUES (1, 1, 'First', 'one'), (2, 1, 'Second', NULL)",
        "INSERT INTO remarks (id, entry_id, writer_id, body, rating) VALUES (1, 1, 2, 'nice', 5), (2, 1, 1, 'thanks', NULL), (3, 2, 2, 'meh', 2)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    let _ = NOW;
    tx.commit().await?;
    Ok(())
}
