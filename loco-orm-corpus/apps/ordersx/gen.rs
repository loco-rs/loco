//! Ordersx seed over raw sqlx: two authors, eight books (nullable year and label), two log rows.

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
    for (id, name) in [(1i64, "ann"), (2, "bob"), (3, "Cy")] {
        sqlx::query("INSERT INTO authors (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    // (id, author, title, year, label)
    type BookRow = (i64, i64, &'static str, Option<i64>, Option<&'static str>);
    let books: [BookRow; 8] = [
        (1, 1, "Alpha", Some(1990), Some("new")),
        (2, 1, "beta", None, None),
        (3, 2, "Gamma", Some(1980), Some("old")),
        (4, 2, "delta", Some(1990), None),
        (5, 3, "epsilon", None, Some("new")),
        (6, 3, "Zeta", Some(2000), Some("rare")),
        (7, 1, "eta", Some(1980), Some("old")),
        (8, 2, "Theta", Some(2000), None),
    ];
    for (id, author, title, year, label) in books {
        sqlx::query("INSERT INTO books (id, author_id, title, year, label) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .bind(year)
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    for name in ["x", "y"] {
        sqlx::query("INSERT INTO logs (name) VALUES (?)")
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
