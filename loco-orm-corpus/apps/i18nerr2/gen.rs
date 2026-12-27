//! I18nerr seed over raw sqlx (D2800): a few posts and comments; the steps build the invalid records themselves.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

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
    for (i, (t, q, s, k)) in [
        ("first", 1, "draft", None::<&str>),
        ("second", 2, "live", None),
        ("featured", 3, "live", Some("FeaturedPost")),
    ]
    .iter()
    .enumerate()
    {
        sqlx::query("INSERT INTO posts (id, title, qty, status, kind) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(t)
            .bind(q)
            .bind(s)
            .bind(k)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (p, b)) in [(1, "hello"), (1, "again"), (2, "other")]
        .iter()
        .enumerate()
    {
        sqlx::query("INSERT INTO comments (id, post_id, body) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(p)
            .bind(b)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
