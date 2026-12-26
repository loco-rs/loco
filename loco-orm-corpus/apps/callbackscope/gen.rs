//! Callbackscope seed over raw sqlx (D1925): five widgets (one with qty 0, one locked) and their parts.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (name, qty, status)
const WIDGETS: &[(&str, i32, &str)] = &[
    ("alpha", 5, "open"),
    ("beta", 0, "open"),
    ("gamma", 120, "open"),
    ("delta", 7, "locked"),
    ("", 3, "open"),
];
/// (widget, label)
const PARTS: &[(i64, &str)] = &[
    (1, "a1"),
    (1, "a2"),
    (3, "g1"),
    (4, "d1"),
    (4, "d2"),
    (4, "d3"),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(url, &["widgets", "parts"]).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, (n, q, s)) in WIDGETS.iter().enumerate() {
        sqlx::query("INSERT INTO widgets (id, name, qty, status) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(q)
            .bind(s)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (w, l)) in PARTS.iter().enumerate() {
        sqlx::query("INSERT INTO parts (id, widget_id, label) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(w)
            .bind(l)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
