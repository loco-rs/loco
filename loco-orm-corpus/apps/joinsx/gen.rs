//! Joinsx seed over raw sqlx: two countries, four authors (one without a country, one without posts),
//! six posts, seven comments (two spam; one author comments on their own post).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const COUNTRIES: &[(i64, &str)] = &[(1, "NL"), (2, "BR")];
/// (id, name, country)
const AUTHORS: &[(i64, &str, Option<i64>)] = &[
    (1, "Ann", Some(1)),
    (2, "Bob", Some(2)),
    (3, "Cleo", None),
    (4, "Dan", Some(1)),
];
/// (id, author, title, status)
const POSTS: &[(i64, i64, &str, &str)] = &[
    (1, 1, "p1", "published"),
    (2, 1, "p2", "draft"),
    (3, 2, "p3", "published"),
    (4, 2, "p4", "published"),
    (5, 3, "p5", "draft"),
    (6, 1, "p6", "published"),
];
/// (id, post, commenter, body, spam)
const COMMENTS: &[(i64, i64, i64, &str, i64)] = &[
    (1, 1, 2, "c1", 0),
    (2, 1, 3, "c2", 1),
    (3, 3, 2, "c3", 0),
    (4, 3, 1, "c4", 0),
    (5, 3, 1, "c5", 1),
    (6, 4, 4, "c6", 0),
    (7, 6, 2, "c7", 0),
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
    for (id, name) in COUNTRIES {
        sqlx::query("INSERT INTO countries (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, country) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name, country_id) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(country)
            .execute(&mut *tx)
            .await?;
    }
    for (id, author, title, status) in POSTS {
        sqlx::query("INSERT INTO posts (id, author_id, title, status) VALUES (?,?,?,?)")
            .bind(id)
            .bind(author)
            .bind(title)
            .bind(status)
            .execute(&mut *tx)
            .await?;
    }
    for (id, post, commenter, body, spam) in COMMENTS {
        sqlx::query(
            "INSERT INTO comments (id, post_id, commenter_id, body, spam) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(post)
        .bind(commenter)
        .bind(body)
        .bind(spam)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
