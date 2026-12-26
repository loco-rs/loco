//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1).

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
    let mut tx = c.begin().await?;
    // (id, name, alt, body)
    let words: &[(i64, &str, Option<&str>, Option<&str>)] = &[
        (1, "plain", None, None),
        (2, "empty-alt", Some(""), Some("")),
        (3, "spaces", Some("  "), Some(" x ")),
        (4, "ünï 😀", Some("ü"), Some("x")),
    ];
    for (id, name, alt, body) in words {
        sqlx::query("INSERT INTO words (id, name, alt, body) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(alt)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO nums (id, tag, tiny) VALUES (1, 'zero', 0)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO moments (id, tag) VALUES (1, 'blank')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
