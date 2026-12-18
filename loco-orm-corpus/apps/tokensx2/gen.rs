//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1): user 1 and team 1 share an id.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    let ts = "2025-01-01 00:30:00.000000";
    sqlx::query("INSERT INTO users (email, token, init_token, created_at, updated_at) VALUES ('seed@x', 'seedtokenseedtokenseedtok', 'seedinitseedinitseedinit', ?, ?)")
        .bind(ts).bind(ts).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO teams (name, created_at, updated_at) VALUES ('seed team', ?, ?)")
        .bind(ts)
        .bind(ts)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
