//! Findcreate seed over raw sqlx: six users, four tags, seven notes (two bodies appear twice).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const NOW: &str = "2025-01-01 00:30:00.000000";
/// (email, name, role, age, logins)
const USERS: &[(&str, &str, &str, Option<i32>, i32)] = &[
    ("ada@x.io", "Ada", "admin", Some(36), 5),
    ("bo@x.io", "Bo", "member", Some(28), 2),
    ("cy@x.io", "Cy", "member", None, 0),
    ("di@x.io", "Di", "guest", Some(41), 1),
    ("ed@x.io", "Ed", "member", Some(28), 9),
    ("flo@x.io", "Flo", "admin", Some(52), 3),
];
/// (name, kind)
const TAGS: &[(&str, Option<&str>)] = &[
    ("rust", Some("lang")),
    ("ruby", Some("lang")),
    ("sql", None),
    ("ops", Some("area")),
];
/// (body, kind)
const NOTES: &[(&str, &str)] = &[
    ("alpha", "a"),
    ("beta", "a"),
    ("beta", "b"),
    ("gamma", "b"),
    ("delta", "b"),
    ("epsilon", "c"),
    ("alpha", "c"),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (i, (e, n, r, a, l)) in USERS.iter().enumerate() {
        sqlx::query("INSERT INTO users (id, email, name, role, age, logins, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(e).bind(n).bind(r).bind(a).bind(l).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, (n, k)) in TAGS.iter().enumerate() {
        sqlx::query("INSERT INTO tags (id, name, kind) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(k)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (b, k)) in NOTES.iter().enumerate() {
        sqlx::query("INSERT INTO notes (id, body, kind) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(b)
            .bind(k)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
