//! Stockroom seed over raw sqlx. Seven locations, eight items, sixteen moves.
//! Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`; JSON as text.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00.000000";

/// (name, parent)
const LOCATIONS: &[(&str, Option<i64>)] = &[
    ("Warehouse", None),
    ("Aisle A", Some(1)),
    ("Aisle B", Some(1)),
    ("Shelf A1", Some(2)),
    ("Shelf A2", Some(2)),
    ("Bin A1a", Some(4)),
    ("Dock", None),
];
/// (sku, name, kind, price, qty, attrs)
const ITEMS: &[(&str, &str, &str, &str, i32, &str)] = &[
    (
        "HAM-1",
        "Hammer",
        "tool",
        "12.50",
        40,
        r#"{"color":"red","weight":0.8,"tags":["steel","hand"],"dims":{"w":30,"h":4}}"#,
    ),
    (
        "SAW-1",
        "Saw",
        "tool",
        "18.99",
        15,
        r#"{"color":"blue","weight":0.6,"tags":["steel"],"dims":{"w":55,"h":9}}"#,
    ),
    (
        "BLT-8",
        "Bolt M8",
        "part",
        "0.35",
        900,
        r#"{"color":"grey","weight":0.02,"tags":["steel","small"],"dims":{"w":3,"h":3}}"#,
    ),
    (
        "NUT-8",
        "Nut M8",
        "part",
        "0.20",
        1200,
        r#"{"color":"grey","weight":0.01,"tags":["steel","small"]}"#,
    ),
    (
        "OIL-1",
        "Machine oil",
        "fluid",
        "7.25",
        60,
        r#"{"color":"amber","weight":0.9,"tags":["liquid"],"hazard":true}"#,
    ),
    (
        "GRS-1",
        "Grease",
        "fluid",
        "9.10",
        25,
        r#"{"weight":0.5,"tags":["liquid","tub"],"hazard":false}"#,
    ),
    (
        "BOX-S",
        "Small box",
        "packaging",
        "0.80",
        300,
        r#"{"color":"brown","weight":0.05,"tags":[]}"#,
    ),
    (
        "BOX-L",
        "Large box",
        "packaging",
        "1.60",
        120,
        r#"{"color":"brown","weight":0.12,"tags":["bulk"],"dims":{"w":60,"h":40}}"#,
    ),
];
/// (item, location, delta, unit_cost, meta or None)
const MOVES: &[(i64, i64, i32, &str, Option<&str>)] = &[
    (
        1,
        4,
        50,
        "8.2500",
        Some(r#"{"po":"P1","batch":{"id":1,"ok":true}}"#),
    ),
    (1, 4, -10, "8.2500", Some(r#"{"order":"O1"}"#)),
    (
        2,
        5,
        20,
        "11.0000",
        Some(r#"{"po":"P2","batch":{"id":2,"ok":true}}"#),
    ),
    (2, 5, -5, "11.0000", None),
    (
        3,
        6,
        1000,
        "0.1200",
        Some(r#"{"po":"P3","batch":{"id":3,"ok":false}}"#),
    ),
    (3, 6, -100, "0.1200", Some(r#"{"order":"O2"}"#)),
    (4, 6, 1300, "0.0700", Some(r#"{"po":"P3"}"#)),
    (4, 6, -100, "0.0700", None),
    (
        5,
        3,
        70,
        "4.5000",
        Some(r#"{"po":"P4","batch":{"id":4,"ok":true}}"#),
    ),
    (5, 3, -10, "4.5000", Some(r#"{"order":"O3"}"#)),
    (6, 3, 30, "5.7500", Some(r#"{"po":"P4"}"#)),
    (6, 3, -5, "5.7500", None),
    (7, 7, 400, "0.3333", Some(r#"{"po":"P5"}"#)),
    (7, 7, -100, "0.3333", Some(r#"{"order":"O4"}"#)),
    (
        8,
        7,
        150,
        "0.9000",
        Some(r#"{"po":"P5","batch":{"id":5,"ok":true}}"#),
    ),
    (8, 7, -30, "0.9000", None),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(url, &["items", "moves"]).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, (name, parent)) in LOCATIONS.iter().enumerate() {
        sqlx::query("INSERT INTO locations (id, name, parent_id) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(name)
            .bind(parent)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (sku, name, kind, price, qty, attrs)) in ITEMS.iter().enumerate() {
        sqlx::query("INSERT INTO items (id, sku, name, kind, price, qty, attrs, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(sku).bind(name).bind(kind).bind(price).bind(qty).bind(attrs).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, (item, loc, delta, cost, meta)) in MOVES.iter().enumerate() {
        sqlx::query("INSERT INTO moves (id, item_id, location_id, delta, unit_cost, meta, moved_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(item).bind(loc).bind(delta).bind(cost).bind(meta).bind(NOW)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
