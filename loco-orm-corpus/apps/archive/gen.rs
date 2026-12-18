//! Archive seed over raw sqlx (D1841): four collections (one empty), four authors (one without documents),
//! nine documents (two without an author), reviews and labels.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (name, tier)
const COLLECTIONS: &[(&str, i32)] = &[("Maps", 1), ("Letters", 2), ("Photos", 1), ("Vacant", 3)];
/// (name, active)
const AUTHORS: &[(&str, i32)] = &[("Ada", 1), ("Bea", 1), ("Cal", 0), ("Dee", 1)];
/// (collection, author, title, year, published)
const DOCUMENTS: &[(i64, Option<i64>, &str, i32, i32)] = &[
    (1, Some(1), "Atlas", 1950, 1),
    (1, Some(2), "Chart", 1980, 1),
    (1, None, "Sketch", 1920, 0),
    (2, Some(1), "Diary", 1990, 1),
    (2, Some(3), "Draft", 2000, 0),
    (2, Some(2), "Letter", 1960, 1),
    (3, Some(2), "Portrait", 2010, 1),
    (3, Some(3), "Snapshot", 2015, 0),
    (3, None, "Negative", 1999, 1),
];
/// (document, score, flagged)
const REVIEWS: &[(i64, i32, i32)] = &[
    (1, 5, 0),
    (1, 3, 1),
    (2, 4, 0),
    (4, 2, 1),
    (4, 5, 0),
    (4, 1, 1),
    (6, 4, 0),
    (7, 5, 0),
    (7, 5, 1),
    (8, 2, 0),
];
/// (document, name)
const LABELS: &[(i64, &str)] = &[
    (1, "rare"),
    (1, "map"),
    (2, "map"),
    (4, "rare"),
    (7, "photo"),
    (9, "photo"),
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
    for (i, (n, t)) in COLLECTIONS.iter().enumerate() {
        sqlx::query("INSERT INTO collections (id, name, tier) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(t)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (n, a)) in AUTHORS.iter().enumerate() {
        sqlx::query("INSERT INTO authors (id, name, active) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(a != &0)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (c, a, t, y, p)) in DOCUMENTS.iter().enumerate() {
        sqlx::query("INSERT INTO documents (id, collection_id, author_id, title, year, published) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(c).bind(a).bind(t).bind(y).bind(p != &0).execute(&mut *tx).await?;
    }
    for (i, (d, s, f)) in REVIEWS.iter().enumerate() {
        sqlx::query("INSERT INTO reviews (id, document_id, score, flagged) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(d)
            .bind(s)
            .bind(f != &0)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (d, n)) in LABELS.iter().enumerate() {
        sqlx::query("INSERT INTO labels (id, document_id, name) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(d)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
