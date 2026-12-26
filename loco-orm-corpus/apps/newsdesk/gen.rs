//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Generated columns
//! (`title_len`, `headline`) are never named: the database computes them.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const DESKS: &[(i64, &str, &str)] = &[
    (1, "world", "World"),
    (2, "tech", "Technology"),
    (3, "arts", "Arts & Culture"),
    (4, "local", "Local"),
];

// (id, desk, slug, title, body, priority)
type S = (i64, i64, &'static str, &'static str, &'static str, i32);
const STORIES: &[S] = &[
    (
        1,
        1,
        "apple-harvest",
        "apple harvest",
        "Orchards report a record apple harvest this autumn.",
        3,
    ),
    (
        2,
        1,
        "apple-prices",
        "Apple prices",
        "Prices for apple varieties rose as the harvest ended.",
        2,
    ),
    (
        3,
        1,
        "aepple",
        "Äpple festival",
        "The old Äpple festival returns to the market square.",
        1,
    ),
    (
        4,
        2,
        "zebra-crossing",
        "zebra crossing",
        "A smart zebra crossing reads the traffic and the weather.",
        4,
    ),
    (
        5,
        2,
        "zebra-tech",
        "Zebra Technologies",
        "Zebra scanners are in every warehouse database.",
        5,
    ),
    (
        6,
        3,
        "eclair",
        "eclair",
        "The eclair is back: patisseries queue for the first batch.",
        0,
    ),
    (
        7,
        3,
        "emigre",
        "émigré poets",
        "Émigré poets gather for a reading of the classic works.",
        2,
    ),
    (
        8,
        3,
        "eclair-guide",
        "Eclair guide",
        "A guide to the eclair and its cousins, the profiterole and the bun.",
        1,
    ),
    (
        9,
        4,
        "banana-bread",
        "banana bread",
        "Local bakers swap banana bread recipes at the fair.",
        1,
    ),
    (
        10,
        4,
        "banana-ban",
        "Banana ban",
        "Council debates a ban on banana skins left on pavements.",
        2,
    ),
    (
        11,
        2,
        "search-engine",
        "A search engine in Rust",
        "The new search engine ranks documents with full text and fast indexes on every database.",
        4,
    ),
    (
        12,
        2,
        "search-tips",
        "Search tips",
        "Ten tips for running a database search at scale: index the text, rank the hits.",
        3,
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
    for (id, slug, name) in DESKS {
        sqlx::query("INSERT INTO desks (id, slug, name) VALUES (?, ?, ?)")
            .bind(id)
            .bind(slug)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, desk, slug, title, body, priority) in STORIES {
        sqlx::query(
            "INSERT INTO stories (id, desk_id, slug, title, body, priority) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(desk)
        .bind(slug)
        .bind(title)
        .bind(body)
        .bind(priority)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
