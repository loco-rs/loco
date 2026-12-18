//! Museum seed over raw sqlx: three galleries, ten artworks, four loans, six notes. Rows are stamped
//! `OLD` so a `touch` at `NOW` is visible. Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const OLD: &str = "2024-06-01 12:00:00.000000";

/// (name, floor)
const GALLERIES: &[(&str, i32)] = &[("Impressionists", 1), ("Moderns", 2), ("Annex", 3)];
/// (gallery, title, kind, status, year, value)
const ARTWORKS: &[(i64, &str, &str, &str, i32, i32)] = &[
    (1, "Water Lilies", "Painting", "on_view", 1906, 900),
    (1, "Haystacks", "Painting", "on_view", 1891, 700),
    (1, "The Thinker", "Sculpture", "on_view", 1904, 800),
    (2, "Composition VIII", "Painting", "on_view", 1923, 650),
    (2, "Bird in Space", "Sculpture", "loaned", 1923, 500),
    (2, "Untitled", "Painting", "draft", 1950, 120),
    (2, "Torso", "Sculpture", "retired", 1930, 90),
    (1, "Sketchbook", "Painting", "draft", 1880, 40),
    (2, "Mobile", "Sculpture", "on_view", 1960, 300),
    (2, "Blue Nude", "Painting", "loaned", 1952, 410),
];
/// (artwork, borrower, days)
const LOANS: &[(i64, &str, i32)] = &[
    (5, "Tate", 90),
    (5, "MoMA", 30),
    (10, "Louvre", 60),
    (1, "Orsay", 45),
];
/// (noteable type, noteable id, body)
const NOTES: &[(&str, i64, &str)] = &[
    ("Gallery", 1, "Reopens May"),
    ("Artwork", 1, "Restored 2019"),
    ("Artwork", 1, "Check varnish"),
    ("Artwork", 5, "Insured"),
    ("Gallery", 2, "Floor repaint"),
    ("Artwork", 9, "Motor serviced"),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(url, &["galleries", "artworks"]).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, (name, floor)) in GALLERIES.iter().enumerate() {
        let id = i as i64 + 1;
        let n = ARTWORKS.iter().filter(|a| a.0 == id).count() as i64;
        sqlx::query("INSERT INTO galleries (id, name, floor, artworks_count, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(name).bind(floor).bind(n).bind(OLD).bind(OLD)
            .execute(&mut *tx).await?;
    }
    for (i, (g, title, kind, status, year, value)) in ARTWORKS.iter().enumerate() {
        sqlx::query("INSERT INTO artworks (id, gallery_id, title, kind, status, year, value, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,0,?,?)")
            .bind(i as i64 + 1).bind(g).bind(title).bind(kind).bind(status).bind(year).bind(value).bind(OLD).bind(OLD)
            .execute(&mut *tx).await?;
    }
    for (i, (a, who, days)) in LOANS.iter().enumerate() {
        sqlx::query("INSERT INTO loans (id, artwork_id, borrower, days) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(a)
            .bind(who)
            .bind(days)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (ty, id, body)) in NOTES.iter().enumerate() {
        sqlx::query("INSERT INTO notes (id, noteable_type, noteable_id, body, created_at) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1).bind(ty).bind(id).bind(body).bind(OLD)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
