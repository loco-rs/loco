use crate::models::{Post, User};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

fn ts(s: &str) -> DateTime<Utc> {
    s.parse().expect("valid RFC3339")
}

pub async fn migrate(db: &SqlitePool) -> anyhow::Result<Value> {
    sqlx::migrate!("./migrations").run(db).await?;
    Ok(json!("ok"))
}

async fn insert_user(
    db: &SqlitePool,
    email: &str,
    name: &str,
    at: DateTime<Utc>,
) -> sqlx::Result<User> {
    sqlx::query_as("INSERT INTO users (email, name, created_at) VALUES (?, ?, ?) RETURNING *")
        .bind(email)
        .bind(name)
        .bind(at)
        .fetch_one(db)
        .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_post<'e, E: sqlx::SqliteExecutor<'e>>(
    db: E,
    user_id: i64,
    title: &str,
    body: Option<&str>,
    votes: i64,
    published_at: Option<DateTime<Utc>>,
    at: DateTime<Utc>,
) -> sqlx::Result<Post> {
    sqlx::query_as(
        "INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING *",
    )
    .bind(user_id)
    .bind(title)
    .bind(body)
    .bind(votes)
    .bind(published_at)
    .bind(at)
    .bind(at)
    .fetch_one(db)
    .await
}

pub async fn seed(db: &SqlitePool) -> anyhow::Result<Value> {
    let t0 = ts("2026-01-01T00:00:00Z");
    let alice = insert_user(db, "alice@x.test", "Alice", t0).await?;
    let bob = insert_user(db, "bob@x.test", "Bob", t0).await?;
    insert_post(
        db,
        alice.id,
        "A1",
        Some("b"),
        5,
        Some(ts("2026-01-01T00:00:00Z")),
        t0,
    )
    .await?;
    insert_post(
        db,
        alice.id,
        "A2",
        None,
        20,
        Some(ts("2026-02-01T00:00:00Z")),
        t0,
    )
    .await?;
    insert_post(db, alice.id, "A3", Some("b"), 30, None, t0).await?;
    insert_post(
        db,
        bob.id,
        "B1",
        None,
        15,
        Some(ts("2026-03-01T00:00:00Z")),
        t0,
    )
    .await?;
    Ok(json!({"users": 2, "posts": 4}))
}

pub async fn find(db: &SqlitePool) -> anyhow::Result<Value> {
    let by_pk: User = sqlx::query_as("SELECT * FROM users WHERE id = ?")
        .bind(1_i64)
        .fetch_one(db)
        .await?;
    let by_email: User = sqlx::query_as("SELECT * FROM users WHERE email = ?")
        .bind("bob@x.test")
        .fetch_one(db)
        .await?;
    Ok(json!({"by_pk": by_pk.email, "by_email": by_email.email}))
}

pub async fn filter(db: &SqlitePool) -> anyhow::Result<Value> {
    let posts: Vec<Post> = sqlx::query_as(
        "SELECT * FROM posts WHERE votes > ? AND published_at IS NOT NULL ORDER BY published_at DESC LIMIT ?",
    )
    .bind(10_i64)
    .bind(10_i64)
    .fetch_all(db)
    .await?;
    Ok(json!(posts
        .into_iter()
        .map(|p| p.title)
        .collect::<Vec<_>>()))
}

pub async fn update(db: &SqlitePool) -> anyhow::Result<Value> {
    let mut post: Post = sqlx::query_as("SELECT * FROM posts WHERE title = ?")
        .bind("A1")
        .fetch_one(db)
        .await?;
    post.title = "A1-edited".into();
    // No change tracking: the author decides which columns the UPDATE writes.
    sqlx::query("UPDATE posts SET title = ? WHERE id = ?")
        .bind(&post.title)
        .bind(post.id)
        .execute(db)
        .await?;
    Ok(json!(post.title))
}

pub async fn eager(db: &SqlitePool) -> anyhow::Result<Value> {
    // users with their posts: 2 statements, IN-list built with sqlx's QueryBuilder
    let users: Vec<User> = sqlx::query_as("SELECT * FROM users ORDER BY id")
        .fetch_all(db)
        .await?;
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
    let mut sep = qb.separated(", ");
    for u in &users {
        sep.push_bind(u.id);
    }
    qb.push(") ORDER BY title");
    let posts: Vec<Post> = qb.build_query_as().fetch_all(db).await?;
    let users_with_posts: Vec<Value> = users
        .iter()
        .map(|u| {
            let titles: Vec<&str> = posts
                .iter()
                .filter(|p| p.user_id == u.id)
                .map(|p| p.title.as_str())
                .collect();
            json!({"email": u.email, "posts": titles})
        })
        .collect();

    // posts with their user's email: 1 statement (JOIN)
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT posts.title, users.email FROM posts JOIN users ON users.id = posts.user_id ORDER BY posts.id",
    )
    .fetch_all(db)
    .await?;
    let posts_with_user: Vec<Value> = rows
        .into_iter()
        .map(|(t, e)| json!({"title": t, "email": e}))
        .collect();
    Ok(json!({"users_with_posts": users_with_posts, "posts_with_user": posts_with_user}))
}

pub async fn count(db: &SqlitePool) -> anyhow::Result<Value> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT users.email, COUNT(posts.id) FROM users LEFT JOIN posts ON posts.user_id = users.id \
         GROUP BY users.id ORDER BY users.id",
    )
    .fetch_all(db)
    .await?;
    Ok(json!(rows
        .into_iter()
        .map(|(e, n)| (e, json!(n)))
        .collect::<serde_json::Map<_, _>>()))
}

pub async fn paginate(db: &SqlitePool) -> anyhow::Result<Value> {
    let (page, per) = (2_i64, 2_i64);
    let titles: Vec<(String,)> =
        sqlx::query_as("SELECT title FROM posts ORDER BY id LIMIT ? OFFSET ?")
            .bind(per)
            .bind((page - 1) * per)
            .fetch_all(db)
            .await?;
    let (total,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM posts")
        .fetch_one(db)
        .await?;
    Ok(json!({"titles": titles.into_iter().map(|t| t.0).collect::<Vec<_>>(), "total": total}))
}

async fn txn_body(db: &SqlitePool) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;
    let carol: User =
        sqlx::query_as("INSERT INTO users (email, name, created_at) VALUES (?, ?, ?) RETURNING *")
            .bind("carol@x.test")
            .bind("Carol")
            .bind(ts("2026-01-01T00:00:00Z"))
            .fetch_one(&mut *tx)
            .await?;
    insert_post(
        &mut *tx,
        carol.id,
        "C1",
        None,
        0,
        None,
        ts("2026-01-01T00:00:00Z"),
    )
    .await?;
    anyhow::bail!("deliberate failure; tx dropped without commit => rollback")
}

pub async fn txn(db: &SqlitePool) -> anyhow::Result<Value> {
    let err = txn_body(db).await.expect_err("must fail");
    let (users,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users WHERE email = ?")
        .bind("carol@x.test")
        .fetch_one(db)
        .await?;
    let (posts,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM posts WHERE title = ?")
        .bind("C1")
        .fetch_one(db)
        .await?;
    assert_eq!((users, posts), (0, 0));
    Ok(json!({"error": err.to_string(), "carol_rows": users, "c1_rows": posts}))
}

pub async fn delete(db: &SqlitePool) -> anyhow::Result<Value> {
    sqlx::query("DELETE FROM posts WHERE title = ?")
        .bind("B1")
        .execute(db)
        .await?;
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM posts")
        .fetch_one(db)
        .await?;
    Ok(json!(n))
}
