//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const NOW: &str = "2026-03-01 12:00:00.000000";

/// (id, title, body, day, qty, price, flag)
type R = (
    i64,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    i32,
    Option<&'static str>,
    bool,
);
const ITEMS: &[R] = &[
    (
        1,
        "alpha",
        Some("first"),
        Some("2026-01-02"),
        3,
        Some("9.99"),
        true,
    ),
    (2, "beta", None, None, 0, None, false),
    (
        3,
        "it's \"quoted\"",
        Some("line\nbreak"),
        Some("2026-02-28"),
        7,
        Some("0.50"),
        true,
    ),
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
    for (id, title, body, day, qty, price, flag) in ITEMS {
        sqlx::query("INSERT INTO items (id, title, body, data, day, at, qty, price, flag) VALUES (?, ?, ?, NULL, ?, ?, ?, ?, ?)")
            .bind(id).bind(title).bind(body).bind(day).bind(NOW).bind(qty).bind(price).bind(flag)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
