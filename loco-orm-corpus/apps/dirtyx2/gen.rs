//! Dirtyx2 seed over raw sqlx (D2802): three notes.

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
    for (id, title, body, score, ratio, price, meta, list, done, due) in [
        (
            1i64,
            Some("alpha"),
            "first body",
            3i64,
            0.5f64,
            "1.50",
            Some(r#"{"a":1,"b":[1,2]}"#),
            Some(r#"["x","y"]"#),
            Some(false),
            Some("2026-01-15"),
        ),
        (
            2,
            Some("beta"),
            "second",
            7,
            1.0,
            "20.00",
            None,
            None,
            Some(true),
            None,
        ),
        (
            3,
            None,
            "",
            0,
            0.0,
            "0.00",
            Some("{}"),
            Some("[]"),
            None,
            Some("2026-02-01"),
        ),
    ] {
        sqlx::query("INSERT INTO notes (id, title, body, score, ratio, price, meta, list, done, due) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(title).bind(body).bind(score).bind(ratio).bind(price).bind(meta).bind(list).bind(done).bind(due)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
