//! Lifecycle seed over raw sqlx: eight items, four notes. Rows stamped `OLD`.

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
    let mut tx = c.begin().await?;
    let items: [(i64, &str, i64, bool, Option<i64>); 8] = [
        (1, "alpha", 5, false, None),
        (2, "beta", 0, true, Some(7)),
        (3, "gamma", 2, false, Some(1)),
        (4, "delta", 9, false, None),
        (5, "dup", 1, false, None),
        (6, "dup", 2, false, None),
        (7, "gone", 3, false, None),
        (8, "gone", 4, false, None),
    ];
    for (id, title, views, flagged, score) in items {
        sqlx::query("INSERT INTO items (id, title, views, flagged, score, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(title).bind(views).bind(flagged).bind(score).bind(OLD).bind(OLD).execute(&mut *tx).await?;
    }
    for (id, item, body) in [(1i64, 1i64, "n1"), (2, 1, "n2"), (3, 3, "n3"), (4, 5, "n4")] {
        sqlx::query("INSERT INTO notes (id, item_id, body) VALUES (?,?,?)")
            .bind(id)
            .bind(item)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
