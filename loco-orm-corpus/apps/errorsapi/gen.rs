//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["members"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name, email, age, role, handle) in [
        (1, "alice", "alice@example.com", Some(30), "admin", "ally"),
        (2, "bob", "bob@example.com", None, "user", "bobby"),
    ] {
        sqlx::query(
            "INSERT INTO members (id, name, email, age, role, handle) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(name)
        .bind(email)
        .bind(age)
        .bind(role)
        .bind(handle)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
