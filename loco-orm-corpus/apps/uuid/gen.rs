//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Fixed uuids, fixed
//! timestamps; accounts are created in reverse id order so `created_at` order differs from key order.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub fn account_id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

pub fn post_id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{:012}", 100 + n)
}

// (n, name, created_at)
const ACCOUNTS: &[(u32, &str, &str)] = &[
    (1, "ann", "2026-02-04 09:00:00.000000"),
    (2, "bob", "2026-02-03 09:00:00.000000"),
    (3, "cy", "2026-02-02 09:00:00.000000"),
    (4, "dee", "2026-02-01 09:00:00.000000"),
];

// (n, account n, title)
const POSTS: &[(u32, u32, &str)] = &[
    (1, 1, "alpha"),
    (2, 1, "beta"),
    (3, 2, "gamma"),
    (4, 2, "delta"),
    (5, 2, "epsilon"),
    (6, 3, "zeta"),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_synth_text_pk(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (n, name, at) in ACCOUNTS {
        sqlx::query("INSERT INTO accounts (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)")
            .bind(account_id(*n))
            .bind(name)
            .bind(at)
            .bind(at)
            .execute(&mut *tx)
            .await?;
    }
    for (n, owner, title) in POSTS {
        sqlx::query(
            "INSERT INTO posts (id, account_id, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(post_id(*n))
        .bind(account_id(*owner))
        .bind(title)
        .bind("2026-02-10 09:00:00.000000")
        .bind("2026-02-10 09:00:00.000000")
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
