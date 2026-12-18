//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Raw sqlx cannot
//! encrypt, so the seed is the "before encryption existed" data: four members whose `email`,
//! `ssn` and `notes` are stored as clear text. NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

// (id, handle, email, original_email, ssn, notes, plan, created_at)
type M = (
    i64,
    &'static str,
    &'static str,
    Option<&'static str>,
    &'static str,
    Option<&'static str>,
    &'static str,
    &'static str,
);
const MEMBERS: &[M] = &[
    (
        100,
        "legacy-ann",
        "Ann.Legacy@Example.com",
        None,
        "100-00-0001",
        Some("moved in 2019"),
        "free",
        "2025-01-10 08:00:00.000000",
    ),
    (
        101,
        "legacy-ben",
        "ben@legacy.example",
        None,
        "100-00-0002",
        None,
        "pro",
        "2025-02-11 09:30:00.000000",
    ),
    (
        102,
        "legacy-cy",
        "CY@Legacy.Example",
        None,
        "100-00-0003",
        Some("vip"),
        "pro",
        "2025-03-12 10:45:00.000000",
    ),
    (
        103,
        "legacy-di",
        "di@legacy.example",
        None,
        "100-00-0004",
        Some(""),
        "free",
        "2025-04-13 11:15:00.000000",
    ),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, handle, email, original, ssn, notes, plan, at) in MEMBERS {
        sqlx::query("INSERT INTO members (id, handle, email, original_email, ssn, notes, plan, created_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(handle).bind(email).bind(original).bind(ssn).bind(notes).bind(plan).bind(at)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
