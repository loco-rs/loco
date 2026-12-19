//! Deterministic hand-written seed over raw sqlx.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const AUTHORS: &[(i64, &str)] = &[(1, "Ann"), (2, "Bob"), (3, "Cy")];
// (id, author, title, price_cents, published)
const BOOKS: &[(i64, i64, &str, i32, bool)] = &[
    (1, 1, "Alpha", 1000, true),
    (2, 1, "Beta", 0, true),
    (3, 1, "Gamma", 1500, false),
    (4, 2, "Delta", 2000, true),
    (5, 2, "Epsilon", 2500, true),
    (6, 2, "Zeta", 500, true),
];
// (id, book, qty, sold_on)
const SALES: &[(i64, i64, i32, &str)] = &[
    (1, 1, 3, "2026-01-05"),
    (2, 1, 2, "2026-01-09"),
    (3, 2, 1, "2026-01-12"),
    (4, 4, 10, "2026-02-01"),
    (5, 5, 4, "2026-02-02"),
    (6, 4, 6, "2026-02-14"),
    (7, 3, 1, "2026-02-20"),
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
    for (id, name) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, price, published) in BOOKS {
        sqlx::query(
            "INSERT INTO books (id, author_id, title, price_cents, published) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(author)
        .bind(title)
        .bind(price)
        .bind(published)
        .execute(&mut *tx)
        .await?;
    }
    for (id, book, qty, on) in SALES {
        sqlx::query("INSERT INTO sales (id, book_id, qty, sold_on) VALUES (?,?,?,?)")
            .bind(id)
            .bind(book)
            .bind(qty)
            .bind(on)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
