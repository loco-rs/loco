//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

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
    for (tenant, email, name) in [
        (1, "ann@x.io", "Ann"),
        (1, "bob@x.io", "Bob"),
        (2, "ann@x.io", "Ann B"),
        (2, "cy@x.io", "Cy"),
    ] {
        sqlx::query("INSERT INTO members (tenant_id, email, name) VALUES (?,?,?)")
            .bind(tenant)
            .bind(email)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for name in ["gear", "cog"] {
        sqlx::query("INSERT INTO acme_widgets (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO beta_widgets (name) VALUES ('bolt')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
