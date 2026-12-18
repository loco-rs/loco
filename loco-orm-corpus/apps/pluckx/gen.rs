//! Deterministic hand-written seed over raw sqlx: 3 categories, 9 items.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const CATEGORIES: [(i64, &str); 3] = [(1, "tools"), (2, "toys"), (3, "empty")];

// (id, category, name, kind, level, qty, active, weight, price, made_on, stocked_at)
type Row = (
    i64,
    i64,
    &'static str,
    &'static str,
    i32,
    Option<i32>,
    i32,
    f64,
    &'static str,
    &'static str,
    Option<&'static str>,
);
const ITEMS: [Row; 9] = [
    (
        1,
        1,
        "hammer",
        "steel",
        3,
        Some(10),
        1,
        1.5,
        "12.50",
        "2026-01-05",
        Some("2026-02-01 08:30:00.000000"),
    ),
    (
        2,
        1,
        "saw",
        "steel",
        1,
        None,
        1,
        0.75,
        "20.00",
        "2026-01-06",
        None,
    ),
    (
        3,
        1,
        "drill",
        "steel",
        5,
        Some(4),
        0,
        2.25,
        "99.99",
        "2026-01-07",
        Some("2026-02-02 09:45:30.000000"),
    ),
    (
        4,
        2,
        "kite",
        "paper",
        2,
        Some(7),
        1,
        0.25,
        "5.25",
        "2026-01-08",
        Some("2026-02-03 10:00:00.000000"),
    ),
    (
        5,
        2,
        "ball",
        "rubber",
        4,
        Some(0),
        1,
        0.5,
        "3.10",
        "2026-01-09",
        None,
    ),
    (
        6,
        2,
        "puzzle",
        "paper",
        6,
        Some(2),
        0,
        0.125,
        "15.00",
        "2026-01-10",
        Some("2026-02-04 11:15:00.000000"),
    ),
    (
        7,
        2,
        "yoyo",
        "plastic",
        2,
        Some(9),
        1,
        0.0625,
        "2.75",
        "2026-01-11",
        None,
    ),
    (
        8,
        1,
        "pliers",
        "steel",
        3,
        Some(6),
        1,
        0.5,
        "8.00",
        "2026-01-12",
        Some("2026-02-05 12:00:00.000000"),
    ),
    (
        9,
        2,
        "robot",
        "plastic",
        7,
        None,
        0,
        1.0,
        "49.50",
        "2026-01-13",
        None,
    ),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in CATEGORIES {
        sqlx::query("INSERT INTO categories (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, cat, name, kind, level, qty, active, weight, price, made_on, stocked) in ITEMS {
        sqlx::query(
            "INSERT INTO items (id, category_id, name, kind, level, qty, active, weight, price, made_on, stocked_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(cat)
        .bind(name)
        .bind(kind)
        .bind(level)
        .bind(qty)
        .bind(active)
        .bind(weight)
        .bind(price)
        .bind(made_on)
        .bind(stocked)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
