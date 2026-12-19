//! Enumprefix seed over raw sqlx (D2801): five gadgets over every label and a few NULLs.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

#[allow(clippy::type_complexity)]
const ROWS: &[(
    &str,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    Option<&str>,
    i32,
    Option<i32>,
    Option<i32>,
    i32,
)] = &[
    (
        "alpha",
        Some(0),
        Some(0),
        Some(0),
        Some(0),
        Some(0),
        Some("r"),
        0,
        Some(0),
        Some(0),
        0,
    ),
    (
        "beta",
        Some(1),
        Some(0),
        Some(1),
        Some(1),
        Some(1),
        Some("b"),
        1,
        Some(1),
        Some(1),
        1,
    ),
    (
        "gamma",
        Some(0),
        Some(1),
        Some(0),
        Some(1),
        Some(0),
        Some("r"),
        0,
        None,
        Some(0),
        2,
    ),
    (
        "delta",
        Some(1),
        Some(1),
        Some(1),
        Some(0),
        Some(1),
        None,
        1,
        Some(0),
        None,
        0,
    ),
    ("eps", None, None, None, None, None, None, 0, None, None, 0),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (i, r) in ROWS.iter().enumerate() {
        sqlx::query("INSERT INTO gadgets (id, name, level, lane, tier, stage, grade, tag, sw, opt, vis, strictv) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(r.0).bind(r.1).bind(r.2).bind(r.3).bind(r.4).bind(r.5).bind(r.6).bind(r.7).bind(r.8).bind(r.9).bind(r.10)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
