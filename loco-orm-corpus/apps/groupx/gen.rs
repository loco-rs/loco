//! Groupx seed over raw sqlx: three authors, nine books, sales.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "ann"), (2, "bob"), (3, "cy")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    // (id, author, title, price, pages, year, genre)
    type BookRow = (
        i64,
        i64,
        &'static str,
        &'static str,
        i64,
        Option<i64>,
        &'static str,
    );
    let books: [BookRow; 9] = [
        (1, 1, "alpha", "10.00", 200, Some(1991), "Sci"),
        (2, 1, "beta", "12.50", 300, Some(1995), "sci"),
        (3, 1, "gamma", "8.25", 150, Some(2003), "Fantasy"),
        (4, 2, "delta", "20.00", 500, Some(1999), "Sci"),
        (5, 2, "epsilon", "5.00", 100, None, "Fantasy"),
        (6, 2, "zeta", "7.75", 250, Some(1991), "Fantasy"),
        (7, 3, "eta", "30.00", 400, Some(2010), "Poetry"),
        (8, 3, "theta", "3.00", 50, Some(2011), "Poetry"),
        (9, 1, "iota", "11.00", 220, Some(1993), "sci"),
    ];
    for (id, author, title, price, pages, year, genre) in books {
        sqlx::query("INSERT INTO books (id, author_id, title, price, pages, year, genre) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(author).bind(title).bind(price).bind(pages).bind(year).bind(genre)
            .execute(&mut *tx).await?;
    }
    for (id, book, qty) in [
        (1i64, 1i64, 3i64),
        (2, 1, 2),
        (3, 4, 10),
        (4, 7, 1),
        (5, 9, 4),
        (6, 4, 5),
    ] {
        sqlx::query("INSERT INTO sales (id, book_id, qty) VALUES (?,?,?)")
            .bind(id)
            .bind(book)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
