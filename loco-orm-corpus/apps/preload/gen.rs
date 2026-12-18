//! Preload seed over raw sqlx (D1860): authors, categories, posts, comments, tags and taggings, polymorphic pictures.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const AUTHORS: &[(&str, i32)] = &[("Ann", 1), ("Bob", 1), ("Cy", 0)];
const CATEGORIES: &[&str] = &["News", "Tech"];
/// (author, category, title, published)
const POSTS: &[(i64, Option<i64>, &str, i32)] = &[
    (1, Some(1), "p1", 1),
    (1, Some(2), "p2", 0),
    (2, Some(1), "p3", 1),
    (2, None, "p4", 1),
    (1, Some(1), "p5", 1),
];
/// (post, author, body, score)
const COMMENTS: &[(i64, Option<i64>, &str, i32)] = &[
    (1, Some(2), "c1", 5),
    (1, Some(3), "c2", 2),
    (2, Some(2), "c3", 4),
    (3, Some(1), "c4", 1),
    (3, None, "c5", 4),
    (5, Some(2), "c6", 5),
];
const TAGS: &[&str] = &["rust", "ruby", "sql"];
/// (post, tag)
const TAGGINGS: &[(i64, i64)] = &[(1, 1), (1, 3), (2, 2), (3, 1), (5, 1), (5, 2), (5, 3)];
/// (type, id, url)
const PICTURES: &[(&str, i64, &str)] = &[
    ("Author", 1, "a1.png"),
    ("Post", 1, "p1.png"),
    ("Post", 3, "p3.png"),
    ("Author", 2, "b.png"),
    ("Post", 2, "p2.png"),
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
    for (i, (n, a)) in AUTHORS.iter().enumerate() {
        sqlx::query("INSERT INTO authors (id, name, active) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(a != &0)
            .execute(&mut *tx)
            .await?;
    }
    for (i, n) in CATEGORIES.iter().enumerate() {
        sqlx::query("INSERT INTO categories (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (a, c, t, p)) in POSTS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO posts (id, author_id, category_id, title, published) VALUES (?,?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(a)
        .bind(c)
        .bind(t)
        .bind(p != &0)
        .execute(&mut *tx)
        .await?;
    }
    for (i, (p, a, b, s)) in COMMENTS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO comments (id, post_id, author_id, body, score) VALUES (?,?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(p)
        .bind(a)
        .bind(b)
        .bind(s)
        .execute(&mut *tx)
        .await?;
    }
    for (i, n) in TAGS.iter().enumerate() {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (p, t)) in TAGGINGS.iter().enumerate() {
        sqlx::query("INSERT INTO taggings (id, post_id, tag_id) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(p)
            .bind(t)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (t, id, u)) in PICTURES.iter().enumerate() {
        sqlx::query(
            "INSERT INTO pictures (id, imageable_type, imageable_id, url) VALUES (?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(t)
        .bind(id)
        .bind(u)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
