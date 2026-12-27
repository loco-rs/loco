//! Whereassoc seed over raw sqlx: five authors (one without books), three publishers, ten books (two without a publisher), twelve
//! reviews, three profiles, nine comments on books and authors.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (name, country)
const AUTHORS: &[(&str, &str)] = &[
    ("Ada", "US"),
    ("Bo", "SE"),
    ("Cy", "US"),
    ("Di", "DE"),
    ("Ed", "SE"),
];
const PUBLISHERS: &[&str] = &["North", "South", "East"];
/// (author, publisher, title, year, status)
const BOOKS: &[(i64, Option<i64>, &str, i32, &str)] = &[
    (1, Some(1), "Alpha", 1985, "in_print"),
    (1, Some(2), "Beta", 1999, "in_print"),
    (1, None, "Gamma", 2005, "draft"),
    (2, Some(1), "Delta", 1972, "out_of_print"),
    (2, Some(3), "Epsilon", 2010, "in_print"),
    (3, None, "Zeta", 1990, "in_print"),
    (3, Some(2), "Eta", 2001, "draft"),
    (3, Some(2), "Theta", 2015, "in_print"),
    (4, Some(3), "Iota", 1960, "out_of_print"),
    (4, Some(1), "Kappa", 1995, "in_print"),
];
/// (book, stars)
const REVIEWS: &[(i64, i32)] = &[
    (1, 5),
    (1, 4),
    (2, 3),
    (4, 5),
    (4, 5),
    (5, 2),
    (6, 4),
    (8, 5),
    (8, 1),
    (9, 3),
    (10, 4),
    (10, 4),
];
/// (author, bio)
const PROFILES: &[(i64, &str)] = &[(1, "writes"), (3, "edits"), (4, "translates")];
/// (type, id, body)
const COMMENTS: &[(&str, i64, &str)] = &[
    ("Book", 1, "first"),
    ("Book", 1, "second"),
    ("Book", 4, "classic"),
    ("Book", 8, "recent"),
    ("Author", 1, "fan mail"),
    ("Author", 3, "interview"),
    ("Author", 5, "unknown"),
    ("Book", 10, "reprint"),
    ("Author", 1, "more mail"),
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
    for (i, (n, co)) in AUTHORS.iter().enumerate() {
        sqlx::query("INSERT INTO authors (id, name, country) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(co)
            .execute(&mut *tx)
            .await?;
    }
    for (i, n) in PUBLISHERS.iter().enumerate() {
        sqlx::query("INSERT INTO publishers (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (a, p, t, y, s)) in BOOKS.iter().enumerate() {
        sqlx::query("INSERT INTO books (id, author_id, publisher_id, title, year, status) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(a).bind(p).bind(t).bind(y).bind(s).execute(&mut *tx).await?;
    }
    for (i, (b, st)) in REVIEWS.iter().enumerate() {
        sqlx::query("INSERT INTO reviews (id, book_id, stars) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(b)
            .bind(st)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (a, bio)) in PROFILES.iter().enumerate() {
        sqlx::query("INSERT INTO profiles (id, author_id, bio) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(a)
            .bind(bio)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (t, id, body)) in COMMENTS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO comments (id, commentable_type, commentable_id, body) VALUES (?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(t)
        .bind(id)
        .bind(body)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
