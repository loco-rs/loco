//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

/// (id, title): ASCII in both cases, accents, a decomposed and a precomposed é, CJK, emoji.
pub const TITLES: &[&str] = &[
    "alpha",
    "Alpha",
    "apple",
    "Zebra",
    "zèbre",
    "😀 smile",
    "e\u{301}clair",
    "éclair",
    "日本語",
    "ÄÖÜ",
    "ß strasse",
    "STRASSE",
    "🇵🇹 flag",
    "a\u{200b}b",
];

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
    for (i, title) in TITLES.iter().enumerate() {
        sqlx::query("INSERT INTO docs (id, title, body, data) VALUES (?, ?, ?, NULL)")
            .bind(i as i64 + 1)
            .bind(title)
            .bind(format!("body of {title}"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
