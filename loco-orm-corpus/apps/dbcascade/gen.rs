//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for id in 1..=6 {
        sqlx::query("INSERT INTO parents (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(format!("p{id}"))
            .execute(&mut *tx)
            .await?;
    }
    for (sql, parent_ids) in [
        (
            "INSERT INTO kids_cascade (id, parent_id) VALUES (?, ?)",
            [(1, 1), (2, 1), (3, 2)],
        ),
        (
            "INSERT INTO kids_nullify (id, parent_id) VALUES (?, ?)",
            [(1, 3), (2, 3), (3, 6)],
        ),
        (
            "INSERT INTO kids_restrict (id, parent_id) VALUES (?, ?)",
            [(1, 4), (2, 4), (3, 6)],
        ),
        (
            "INSERT INTO kids_noaction (id, parent_id) VALUES (?, ?)",
            [(1, 4), (2, 5), (3, 6)],
        ),
        (
            "INSERT INTO kids_both (id, parent_id) VALUES (?, ?)",
            [(1, 5), (2, 5), (3, 6)],
        ),
        (
            "INSERT INTO kids_deferred (id, parent_id) VALUES (?, ?)",
            [(1, 6), (2, 6), (3, 6)],
        ),
    ] {
        for (id, parent) in parent_ids {
            sqlx::query(sql)
                .bind(id)
                .bind(parent)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
