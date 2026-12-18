//! Cpk seed over raw sqlx: six orders keyed by (shop_id, id), seven books keyed by (author_id, id)
//! that belong to an order through (shop_id, order_id), and three items.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (shop, id, status, total)
const ORDERS: &[(i64, i64, &str, i64)] = &[
    (1, 1, "new", 100),
    (1, 2, "paid", 250),
    (1, 3, "new", 40),
    (2, 1, "new", 75),
    (2, 2, "shipped", 300),
    (3, 1, "paid", 60),
];

/// (author, id, title, shop, order)
const BOOKS: &[(i64, i64, &str, i64, i64)] = &[
    (10, 1, "A", 1, 1),
    (10, 2, "B", 1, 1),
    (11, 1, "C", 1, 2),
    (11, 2, "D", 2, 1),
    (12, 1, "E", 2, 2),
    (12, 2, "F", 2, 2),
    (13, 1, "G", 3, 1),
];

/// (id, shop, name)
const ITEMS: &[(i64, i64, &str)] = &[(1, 1, "i1"), (2, 1, "i2"), (3, 2, "i3")];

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
    for (shop, id, status, total) in ORDERS {
        sqlx::query("INSERT INTO orders (shop_id, id, status, total) VALUES (?,?,?,?)")
            .bind(shop)
            .bind(id)
            .bind(status)
            .bind(total)
            .execute(&mut *tx)
            .await?;
    }
    for (author, id, title, shop, order) in BOOKS {
        sqlx::query(
            "INSERT INTO books (author_id, id, title, shop_id, order_id) VALUES (?,?,?,?,?)",
        )
        .bind(author)
        .bind(id)
        .bind(title)
        .bind(shop)
        .bind(order)
        .execute(&mut *tx)
        .await?;
    }
    for (id, shop, name) in ITEMS {
        sqlx::query("INSERT INTO items (id, shop_id, name) VALUES (?,?,?)")
            .bind(id)
            .bind(shop)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
