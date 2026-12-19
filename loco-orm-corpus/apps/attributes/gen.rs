//! Attributes seed over raw sqlx: three products, stored already normalized.
//! Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00";

type ProductRow = (
    i64,
    &'static str,
    &'static str,
    i64,
    &'static str,
    &'static str,
    &'static str,
    i64,
    &'static str,
    i64,
);
/// (id, name, sku, price cents, tags json text, settings json, status, kind, code, stock)
const PRODUCTS: &[ProductRow] = &[
    (
        1,
        "Anvil",
        "AN-1",
        1999,
        "[\"heavy\"]",
        "{\"color\":\"black\",\"size\":\"xl\"}",
        "live",
        0,
        "C-001",
        5,
    ),
    (
        2, "Balloon", "BA-2", 250, "[]", "{}", "draft", 0, "C-002", 0,
    ),
    (
        3,
        "Course",
        "CO-3",
        4900,
        "[\"online\",\"video\"]",
        "{\"color\":\"blue\"}",
        "retired",
        1,
        "C-003",
        9,
    ),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name, sku, price, tags, settings, status, kind, code, stock) in PRODUCTS {
        sqlx::query("INSERT INTO products (id, name, sku, price, tags, settings, status, kind, code, stock, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(name).bind(sku).bind(price).bind(tags).bind(settings).bind(status)
            .bind(kind).bind(code).bind(stock).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
