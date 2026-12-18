//! Uuidx2 seed over raw sqlx: fixed uuids and timestamps.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const AT: &str = "2026-02-01 09:00:00.000000";

pub fn id(base: u32, n: u32) -> String {
    format!("00000000-0000-4000-8000-{:012}", base + n)
}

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
    for (n, name) in [(1u32, "ann"), (2, "bob"), (3, "cy")] {
        sqlx::query("INSERT INTO accounts (id, name, created_at, updated_at) VALUES (?,?,?,?)")
            .bind(id(0, n))
            .bind(name)
            .bind(AT)
            .bind(AT)
            .execute(&mut *tx)
            .await?;
    }
    for (n, acct, title) in [
        (1u32, 1u32, "alpha"),
        (2, 1, "beta"),
        (3, 2, "gamma"),
        (4, 2, "delta"),
        (5, 2, "epsilon"),
        (6, 3, "zeta"),
    ] {
        sqlx::query(
            "INSERT INTO posts (id, account_id, title, created_at, updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(id(100, n))
        .bind(id(0, acct))
        .bind(title)
        .bind(AT)
        .bind(AT)
        .execute(&mut *tx)
        .await?;
    }
    for (n, label) in [(1u32, "t1"), (2, "t2"), (3, "t3")] {
        sqlx::query("INSERT INTO tags (id, label) VALUES (?,?)")
            .bind(id(200, n))
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    for (n, post, tag) in [(1u32, 1u32, 1u32), (2, 1, 2), (3, 2, 1)] {
        sqlx::query("INSERT INTO post_tags (id, post_id, tag_id) VALUES (?,?,?)")
            .bind(id(300, n))
            .bind(id(100, post))
            .bind(id(200, tag))
            .execute(&mut *tx)
            .await?;
    }
    for (n, ty, sub, body) in [
        (1u32, "Post", id(100, 1), "on alpha"),
        (2, "Post", id(100, 3), "on gamma"),
        (3, "Account", id(0, 2), "on bob"),
    ] {
        sqlx::query("INSERT INTO comments (id, subject_type, subject_id, body) VALUES (?,?,?,?)")
            .bind(id(400, n))
            .bind(ty)
            .bind(sub)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
