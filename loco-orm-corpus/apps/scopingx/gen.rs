//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["owners", "tickets"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (name, tenant, balance) in [("a1", 1, 100), ("a2", 1, 200), ("b1", 2, 300)] {
        sqlx::query("INSERT INTO accounts (name, tenant_id, balance) VALUES (?, ?, ?)")
            .bind(name)
            .bind(tenant)
            .bind(balance)
            .execute(&mut *tx)
            .await?;
    }
    for name in ["ann", "bob"] {
        sqlx::query("INSERT INTO owners (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (owner, title, open) in [
        (1, "t1", true),
        (1, "t2", false),
        (1, "t3", true),
        (2, "t4", true),
        (2, "t5", false),
        (2, "t6", false),
    ] {
        sqlx::query("INSERT INTO tickets (owner_id, title, open) VALUES (?, ?, ?)")
            .bind(owner)
            .bind(title)
            .bind(open)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
