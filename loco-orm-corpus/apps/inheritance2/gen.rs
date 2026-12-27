//! Seed: five staff rows and two notes.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    for (id, ty, name, level) in [
        (1, None::<&str>, "plain", 0),
        (2, Some("Worker"), "wanda", 1),
        (3, Some("Admin::Boss"), "bruno", 5),
        (4, Some("Admin::Director"), "dora", 9),
        (5, Some("Worker"), "walt", 2),
    ] {
        sqlx::query("INSERT INTO staff (id, type, name, level) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(ty)
            .bind(name)
            .bind(level)
            .execute(&mut c)
            .await?;
    }
    for (id, ty, body) in [
        (1, "memo", "first"),
        (2, "Admin::Boss", "looks like a class"),
    ] {
        sqlx::query("INSERT INTO notes (id, type, body) VALUES (?, ?, ?)")
            .bind(id)
            .bind(ty)
            .bind(body)
            .execute(&mut c)
            .await?;
    }
    Ok(())
}
