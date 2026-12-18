//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

/// (id, email, org, handle, nick, code, active, race_key)
type P = (
    i64,
    &'static str,
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    bool,
    Option<&'static str>,
);
const PEOPLE: &[P] = &[
    (
        1,
        "ann@example.com",
        1,
        "ann",
        "Annie",
        Some("c1"),
        true,
        Some("r1"),
    ),
    (2, "bob@example.com", 1, "bob", "Bobby", None, true, None),
    (3, "cat@example.com", 2, "ann", "Cat", None, false, None),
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
    for (id, email, org, handle, nick, code, active, race) in PEOPLE {
        sqlx::query("INSERT INTO people (id, email, org, handle, nick, code, active, race_key) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(email).bind(org).bind(handle).bind(nick).bind(code).bind(active).bind(race)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
