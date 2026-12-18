//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const TS: &str = "2026-03-01 12:00:00.000000";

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
    #[allow(clippy::type_complexity)]
    let products: &[(
        &str,
        &str,
        Option<&str>,
        Option<i32>,
        Option<f64>,
        Option<i64>,
        Option<&str>,
        bool,
        bool,
    )] = &[
        (
            "pen",
            "office",
            Some("1.50"),
            Some(10),
            Some(0.5),
            Some(3_000_000_000),
            Some("2026-01-05"),
            true,
            true,
        ),
        (
            "pad",
            "office",
            Some("4.25"),
            Some(5),
            Some(1.0),
            Some(5_000_000_000),
            Some("2026-02-10"),
            true,
            true,
        ),
        (
            "desk",
            "furniture",
            Some("120.00"),
            Some(2),
            Some(25.5),
            None,
            Some("2026-01-20"),
            false,
            false,
        ),
        (
            "lamp",
            "furniture",
            Some("35.50"),
            None,
            Some(2.25),
            Some(100),
            None,
            true,
            true,
        ),
        (
            "mug",
            "kitchen",
            None,
            Some(30),
            Some(0.35),
            None,
            Some("2026-03-01"),
            true,
            true,
        ),
        (
            "pan",
            "kitchen",
            Some("22.00"),
            Some(7),
            None,
            Some(7),
            Some("2026-02-14"),
            false,
            false,
        ),
        (
            "cup",
            "kitchen",
            Some("3.75"),
            Some(12),
            Some(0.2),
            Some(12),
            Some("2026-02-14"),
            true,
            true,
        ),
        (
            "ink",
            "office",
            Some("9.99"),
            None,
            None,
            None,
            None,
            false,
            true,
        ),
    ];
    for p in products {
        sqlx::query("INSERT INTO products (name, category, price, qty, weight, big, shipped_on, seen_at, active) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(p.0).bind(p.1).bind(p.2).bind(p.3).bind(p.4).bind(p.5).bind(p.6)
            .bind(if p.7 { Some(TS) } else { None })
            .bind(p.8)
            .execute(&mut *tx)
            .await?;
    }
    for (region, customer) in [
        ("north", "alice"),
        ("north", "bob"),
        ("south", "alice"),
        ("south", "carol"),
    ] {
        sqlx::query("INSERT INTO orders (region, customer) VALUES (?,?)")
            .bind(region)
            .bind(customer)
            .execute(&mut *tx)
            .await?;
    }
    for (o, p, q) in [
        (1, 1, 3),
        (1, 2, 1),
        (2, 1, 5),
        (2, 3, 1),
        (3, 5, 10),
        (3, 7, 2),
        (3, 1, 4),
    ] {
        sqlx::query("INSERT INTO line_items (order_id, product_id, qty) VALUES (?,?,?)")
            .bind(o)
            .bind(p)
            .bind(q)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
