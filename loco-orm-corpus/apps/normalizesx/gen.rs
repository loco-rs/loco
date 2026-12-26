//! Normalizesx seed over raw sqlx: five users whose stored values are already normalized (the seed writes them
//! the way `normalizes` would have), one without a phone or nickname. `ssn` is left empty: encrypted
//! values are written through the models.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

type UserRow = (
    i64,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    &'static str,
);
/// (id, email, phone, nickname, code)
const USERS: &[UserRow] = &[
    (1, "ann@example.com", Some("5551001"), Some("annie"), "A1"),
    (2, "bob@example.com", Some("5551002"), None, "B2"),
    (3, "cleo@example.com", None, Some("cl"), "C3"),
    (4, "dan@example.com", Some("5551004"), None, "D4"),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, email, phone, nickname, code) in USERS {
        sqlx::query("INSERT INTO users (id, email, phone, nickname, code) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(email)
            .bind(phone)
            .bind(nickname)
            .bind(code)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
