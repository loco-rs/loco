//! Wherex seed over raw sqlx: two authors, nine books, reviews and loans.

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
    for (id, name) in [(1i64, "ann"), (2, "bob")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    // (id, author, title, year, status, label)
    type BookRow = (
        i64,
        i64,
        &'static str,
        Option<i64>,
        &'static str,
        Option<&'static str>,
    );
    let books: [BookRow; 9] = [
        (1, 1, "alpha", Some(1980), "draft", Some("new")),
        (2, 1, "beta", Some(1990), "published", None),
        (3, 1, "gamma", Some(1995), "published", Some("old")),
        (4, 1, "delta", None, "draft", None),
        (5, 2, "epsilon", Some(2000), "archived", Some("new")),
        (6, 2, "zeta", Some(2005), "published", Some("rare")),
        (7, 2, "eta", Some(1990), "draft", Some("old")),
        (8, 2, "theta", None, "published", Some("new")),
        (9, 2, "iota", Some(2010), "archived", None),
    ];
    for (id, author, title, year, status, label) in books {
        sqlx::query(
            "INSERT INTO books (id, author_id, title, year, status, label) VALUES (?,?,?,?,?,?)",
        )
        .bind(id)
        .bind(author)
        .bind(title)
        .bind(year)
        .bind(status)
        .bind(label)
        .execute(&mut *tx)
        .await?;
    }
    // reviews: books 2 (twice), 3, 6; loans: books 3 (twice), 5, 6.
    for (id, book, rating) in [(1i64, 2i64, 5i64), (2, 2, 4), (3, 3, 3), (4, 6, 5)] {
        sqlx::query("INSERT INTO reviews (id, book_id, rating) VALUES (?,?,?)")
            .bind(id)
            .bind(book)
            .bind(rating)
            .execute(&mut *tx)
            .await?;
    }
    for (id, book, member) in [(1i64, 3i64, "m1"), (2, 3, "m2"), (3, 5, "m1"), (4, 6, "m3")] {
        sqlx::query("INSERT INTO loans (id, book_id, member) VALUES (?,?,?)")
            .bind(id)
            .bind(book)
            .bind(member)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
