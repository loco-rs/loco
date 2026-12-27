//! Deterministic seed over raw sqlx (CONVENTIONS section 1). Fixed data, no randomness.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z
const NOW: &str = "2026-03-01 12:00:00";

type AuthorRow = (
    i64,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    bool,
    i32,
);
/// (id, name, email, bio, active, karma)
const AUTHORS: &[AuthorRow] = &[
    (
        1,
        "ada",
        Some("ada@example.com"),
        Some("Writes about engines."),
        true,
        120,
    ),
    (2, "bo", None, None, false, 0),
    (
        3,
        "cy",
        Some("cy@example.com"),
        Some("Émigré, ünïcode & <tags>"),
        true,
        -5,
    ),
    (4, "di", Some("di@example.com"), None, true, 7),
];

/// (id, author, title, body, price, published, meta)
type P = (
    i64,
    Option<i64>,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    bool,
    &'static str,
);
const POSTS: &[P] = &[
    (
        1,
        Some(1),
        "First post",
        Some("Hello world, this is the first post."),
        Some("12.50"),
        true,
        r#"{"tags":["a","b"],"stats":{"views":10,"ratio":0.5},"flag":true,"none":null}"#,
    ),
    (
        2,
        Some(1),
        "Second post",
        Some("Second body"),
        Some("0.00"),
        false,
        r#"{"tags":[],"stats":{}}"#,
    ),
    (
        3,
        Some(3),
        "Ünïcode ✓ title",
        Some("Quotes \" and \\ and \n newline"),
        Some("-3.10"),
        true,
        r#"[1,2,{"x":null}]"#,
    ),
    (4, None, "Orphan", None, None, false, "{}"),
    (
        5,
        Some(2),
        "Bo's draft",
        None,
        Some("100.00"),
        false,
        "null",
    ),
];

type CommentRow = (i64, i64, Option<i64>, &'static str, Option<i32>);
/// (id, post, author, body, score)
const COMMENTS: &[CommentRow] = &[
    (1, 1, Some(3), "nice", Some(5)),
    (2, 1, None, "anonymous remark", None),
    (3, 1, Some(4), "late", Some(-1)),
    (4, 3, Some(1), "thanks", Some(0)),
    (5, 2, Some(3), "draft comment", Some(2)),
];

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
    for (id, name, email, bio, active, karma) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name, email, bio, active, karma, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(name).bind(email).bind(bio).bind(active).bind(karma).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (id, author, title, body, price, published, meta) in POSTS {
        sqlx::query("INSERT INTO posts (id, author_id, title, body, price, published, meta, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(author).bind(title).bind(body).bind(price).bind(published).bind(meta).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (id, post, author, body, score) in COMMENTS {
        sqlx::query(
            "INSERT INTO comments (id, post_id, author_id, body, score) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(post)
        .bind(author)
        .bind(body)
        .bind(score)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
