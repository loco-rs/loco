//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z;
//! seeded rows are stamped 2026-02-01 so a write that stamps `updated_at` shows.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const TEAMS: &[&str] = &["red", "blue", "green"];

// (team_id, email, name, score, visits, active)
const MEMBERS: &[(i64, &str, &str, i32, i32, bool)] = &[
    (1, "a@x.io", "ann", 10, 0, true),
    (1, "b@x.io", "bob", 20, 1, true),
    (1, "c@x.io", "cy", 30, 2, false),
    (2, "d@x.io", "di", 40, 3, true),
    (2, "e@x.io", "ed", 50, 4, true),
    (2, "f@x.io", "flo", 60, 5, false),
    (3, "g@x.io", "gus", 70, 6, true),
    (3, "h@x.io", "hal", 80, 7, true),
    (3, "i@x.io", "ivy", 90, 8, false),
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
    for name in TEAMS {
        sqlx::query("INSERT INTO teams (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (t, e, n, s, v, a) in MEMBERS {
        sqlx::query("INSERT INTO members (team_id, email, name, score, visits, active, created_at, updated_at) VALUES (?,?,?,?,?,?,'2026-02-01 00:00:00.000000','2026-02-01 00:00:00.000000')")
            .bind(t).bind(e).bind(n).bind(s).bind(v).bind(a)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
