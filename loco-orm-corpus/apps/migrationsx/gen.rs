//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["posts"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (name, age, email) in [
        ("ann", 31, "ann@x.test"),
        ("bob", 42, "bob@x.test"),
        ("cy", 0, "cy@x.test"),
    ] {
        sqlx::query("INSERT INTO people (name, age, email, active) VALUES (?, ?, ?, 1)")
            .bind(name)
            .bind(age)
            .bind(email)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO posts (title, person_id) VALUES ('first', 1), ('second', 2)")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
