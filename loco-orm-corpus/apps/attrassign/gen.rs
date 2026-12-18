//! Attrassign seed over raw sqlx: six accounts; the bios cover NULL, empty, blank and text.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const NOW: &str = "2025-01-01 00:30:00.000000";
/// (name, email, nickname, bio, age, active, score)
type Row = (
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    Option<i32>,
    bool,
    i32,
);
const ACCOUNTS: &[Row] = &[
    (
        "Ada",
        Some("ada@x.io"),
        Some("ace"),
        Some("writes code"),
        Some(36),
        true,
        5,
    ),
    ("Bo", Some("bo@x.io"), None, Some(""), Some(28), true, 0),
    ("Cy", None, Some(""), Some("   "), None, false, 2),
    ("Di", Some("di@x.io"), None, None, Some(0), true, 9),
    ("Ed", Some(""), Some("ed"), Some("0"), Some(41), false, 0),
    (
        "Flo",
        Some("flo@x.io"),
        Some("fl"),
        Some("false"),
        Some(52),
        true,
        3,
    ),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (i, (n, e, k, b, a, act, s)) in ACCOUNTS.iter().enumerate() {
        sqlx::query("INSERT INTO accounts (id, name, email, nickname, bio, age, active, score, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(n).bind(e).bind(k).bind(b).bind(a).bind(act).bind(s).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
