//! Deterministic hand-written seed over raw sqlx. Rows are written as a legacy app would have:
//! the database holds values nobody normalized (normalizes only runs on write).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const EARLIER: &str = "2026-02-01 10:00:00.000000";

// (id, email, name, nickname, phone, first, last, country)
type U = (
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    &'static str,
    &'static str,
    Option<&'static str>,
);
const USERS: &[U] = &[
    (
        1,
        "ada@example.org",
        "Ada Lovelace",
        Some("ada"),
        Some("5551234"),
        "Ada",
        "Lovelace",
        Some("GB"),
    ),
    (
        2,
        " Legacy@Example.org ",
        "Old   Spacing",
        None,
        Some("(555) 987-6543"),
        "grace",
        "HOPPER",
        Some("us"),
    ),
    (
        3,
        "linus@example.org",
        "Linus T",
        Some("lt"),
        None,
        "Linus",
        "Torvalds",
        None,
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
    for (id, email, name, nick, phone, first, last, country) in USERS {
        sqlx::query("INSERT INTO users (id, email, name, nickname, phone, first_name, last_name, country, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(email).bind(name).bind(nick).bind(phone).bind(first).bind(last).bind(country)
            .bind(EARLIER).bind(EARLIER).execute(&mut *tx).await?;
    }
    tx.commit().await
}
