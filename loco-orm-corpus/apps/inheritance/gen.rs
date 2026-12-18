//! Deterministic hand-written seed over raw sqlx. Timestamps are exactly `NOW`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";
pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

// (id, kind, name, folder, size)
type A = (i64, Option<&'static str>, &'static str, Option<i64>, i32);
const ASSETS: &[A] = &[
    (1, Some("Image"), "logo.png", Some(1), 120),
    (2, Some("Image"), "banner.jpg", Some(1), 340),
    (3, Some("Video"), "intro.mp4", Some(1), 9000),
    (4, Some("Clip"), "teaser.mp4", Some(1), 1500),
    (5, Some("Clip"), "trailer.mp4", None, 2500),
    (6, Some("Document"), "spec.pdf", Some(2), 80),
    (7, Some("Document"), "readme.md", Some(2), 4),
    (8, None, "legacy.bin", None, 7),
];

const ARTICLES: &[(i64, Option<&str>, &str, i32)] = &[
    (1, Some("Review"), "A fine book", 600),
    (2, Some("Essay"), "On rivers", 4200),
    (3, Some("Review"), "A long film", 1800),
    (4, None, "Untyped draft", 50),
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
    for (id, name) in [(1, "Media"), (2, "Docs"), (3, "Empty")] {
        sqlx::query("INSERT INTO folders (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, kind, name, folder, size) in ASSETS {
        sqlx::query("INSERT INTO assets (id, kind, name, folder_id, size, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(kind).bind(name).bind(folder).bind(size).bind(NOW).bind(NOW).execute(&mut *tx).await?;
    }
    for (id, kind, title, words) in ARTICLES {
        sqlx::query("INSERT INTO articles (id, kind, title, words) VALUES (?,?,?,?)")
            .bind(id)
            .bind(kind)
            .bind(title)
            .bind(words)
            .execute(&mut *tx)
            .await?;
    }
    // Rails stores the STI *base* class name in a polymorphic type column
    for (id, ty, sid, body) in [
        (1, "Asset", 1, "nice"),
        (2, "Asset", 5, "short"),
        (3, "Asset", 6, "dated"),
        (4, "Article", 2, "good"),
        (5, "Asset", 8, "old"),
    ] {
        sqlx::query("INSERT INTO notes (id, subject_type, subject_id, body) VALUES (?,?,?,?)")
            .bind(id)
            .bind(ty)
            .bind(sid)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    for (id, s) in [(1, "hello"), (2, "world")] {
        sqlx::query("INSERT INTO messages (id, subject) VALUES (?,?)")
            .bind(id)
            .bind(s)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO remarks (id, body) VALUES (1, 'first!')")
        .execute(&mut *tx)
        .await?;
    for (id, ty, eid) in [(1, "Message", 1), (2, "Remark", 1), (3, "Message", 2)] {
        sqlx::query("INSERT INTO entries (id, entryable_type, entryable_id) VALUES (?,?,?)")
            .bind(id)
            .bind(ty)
            .bind(eid)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
