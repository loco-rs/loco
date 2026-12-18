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
    for (id, name, qty, born, flag, at, note) in [
        (
            1,
            "o'brien",
            1,
            "2020-01-02",
            true,
            "2026-03-01 12:00:00.000000",
            Some("n1"),
        ),
        (
            2,
            "100%",
            2,
            "2021-02-03",
            false,
            "2026-03-02 12:00:00.000000",
            None,
        ),
        (
            3,
            "a_b",
            3,
            "2022-03-04",
            true,
            "2026-03-03 12:00:00.000000",
            Some("n3"),
        ),
        (
            4,
            "back\\slash",
            5,
            "2023-04-05",
            false,
            "2026-03-04 12:00:00.000000",
            None,
        ),
        (
            5,
            "Alpha",
            9,
            "2024-05-06",
            true,
            "2026-03-05 12:00:00.000000",
            Some("n5"),
        ),
    ] {
        sqlx::query(
            "INSERT INTO items (id, name, qty, born, flag, at, note) VALUES (?,?,?,?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(qty)
        .bind(born)
        .bind(flag)
        .bind(at)
        .bind(note)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
