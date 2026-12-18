//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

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
    let ts = "2026-02-01 00:00:00.000000";
    sqlx::query("INSERT INTO articles (kind, title, slug, body, views, lock_version, created_at, updated_at) VALUES (NULL, 'alpha', 'alpha', 'first body', 3, 4, ?, ?)")
        .bind(ts).bind(ts).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO articles (kind, title, slug, body, views, lock_version, created_at, updated_at) VALUES ('FeaturedArticle', 'beta', 'beta', 'second body', 5, 0, ?, ?)")
        .bind(ts).bind(ts).execute(&mut *tx).await?;
    for body in ["c1", "c2"] {
        sqlx::query("INSERT INTO comments (article_id, body) VALUES (1, ?)")
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
