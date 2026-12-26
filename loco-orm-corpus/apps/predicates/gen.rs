//! Predicates seed over raw sqlx: twelve rows with NULLs in `a`, `b` and `name`, and names holding the
//! LIKE metacharacters (`%`, `_`, backslash, the escape `!`, a quote).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

/// (id, a, b, name)
type Row = (i64, Option<i64>, Option<i64>, Option<&'static str>);
const ITEMS: &[Row] = &[
    (1, Some(1), Some(1), Some("plain")),
    (2, Some(2), None, Some("100%")),
    (3, Some(3), Some(1), Some("a_b")),
    (4, None, Some(1), Some("ab")),
    (5, None, None, Some("back\\slash")),
    (6, Some(5), Some(2), Some("it's")),
    (7, Some(4), None, Some("50% off")),
    (8, None, Some(2), Some("under_score")),
    (9, Some(6), Some(1), Some("!bang")),
    (10, Some(7), Some(3), Some("%lead")),
    (11, Some(2), Some(2), Some("trail_")),
    (12, Some(3), None, None),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, a, b, name) in ITEMS {
        sqlx::query("INSERT INTO items (id, a, b, name) VALUES (?,?,?,?)")
            .bind(id)
            .bind(a)
            .bind(b)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
