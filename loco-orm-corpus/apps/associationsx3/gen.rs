//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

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
    let mut tx = c.begin().await?;
    for (uid, name) in [("w1", "ann"), ("w2", "bob"), ("w3", "cy")] {
        sqlx::query("INSERT INTO writers (uid, name) VALUES (?, ?)")
            .bind(uid)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (writer, title, position, published) in [
        (Some("w1"), "a1", 1, true),
        (Some("w1"), "a2", 3, false),
        (Some("w1"), "a3", 2, true),
        (Some("w2"), "b1", 1, true),
        (None, "o1", 1, true),
        (Some("w9"), "d1", 1, true),
    ] {
        sqlx::query(
            "INSERT INTO articles (writer_uid, title, position, published) VALUES (?, ?, ?, ?)",
        )
        .bind(writer)
        .bind(title)
        .bind(position)
        .bind(published)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
