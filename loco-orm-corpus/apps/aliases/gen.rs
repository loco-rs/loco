//! Deterministic hand-written seed over raw sqlx.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const ARTICLES: &[(i64, &str, Option<&str>, i32)] = &[
    (1, "Alpha", Some("first"), 5),
    (2, "Beta", None, 2),
    (3, "Gamma", Some("third"), 9),
    (4, "Delta", Some("first"), 0),
    (5, "Alpha", Some("again"), 7),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, title, summary, hits) in ARTICLES {
        sqlx::query("INSERT INTO articles (id, title, summary, hits) VALUES (?,?,?,?)")
            .bind(id)
            .bind(title)
            .bind(summary)
            .bind(hits)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
