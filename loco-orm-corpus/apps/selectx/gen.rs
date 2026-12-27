//! Selectx seed over raw sqlx: three authors, seven books.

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
    for (id, name, born) in [(1i64, "ann", 1970i64), (2, "bob", 1985), (3, "cy", 1990)] {
        sqlx::query("INSERT INTO authors (id, name, born) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(born)
            .execute(&mut *tx)
            .await?;
    }
    // (id, author, title, price, pages, label)
    type BookRow = (
        i64,
        i64,
        &'static str,
        &'static str,
        i64,
        Option<&'static str>,
    );
    let books: [BookRow; 7] = [
        (1, 1, "alpha", "12.50", 100, Some("new")),
        (2, 1, "beta", "8.00", 250, None),
        (3, 1, "gamma", "30.00", 80, Some("new")),
        (4, 2, "delta", "15.25", 320, Some("old")),
        (5, 2, "epsilon", "15.25", 90, None),
        (6, 3, "zeta", "5.00", 40, Some("old")),
        (7, 3, "eta", "22.40", 410, Some("new")),
    ];
    for (id, author, title, price, pages, label) in books {
        sqlx::query(
            "INSERT INTO books (id, author_id, title, price, pages, label) VALUES (?,?,?,?,?,?)",
        )
        .bind(id)
        .bind(author)
        .bind(title)
        .bind(price)
        .bind(pages)
        .bind(label)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
