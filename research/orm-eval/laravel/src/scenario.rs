use laravel::db::{self, col};
use laravel::model::{Relation as _, create, update};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{Post, User};

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

/// 1. The documented way is the app binary's `migrate` command (docs/migrations.md "Running
/// migrations"); there is no public in-process migrator, so re-run this binary as `migrate --force`.
pub fn migrate(db_path: &str) -> laravel::Result<(Value, Vec<String>)> {
    let output = std::process::Command::new(std::env::current_exe()?)
        .args(["migrate", "--force"])
        .env("BENCH_DB", db_path)
        .env("BENCH_SQL_TO_STDERR", "1")
        .output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let sql: Vec<String> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("SQL\t").map(str::to_owned))
        .collect();
    if !output.status.success() {
        return Err(laravel::Error::msg(format!(
            "migrate failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            stderr
        )));
    }
    Ok((json!({ "exit_code": output.status.code(), "statements": sql.len() }), sql))
}

/// 2.
pub async fn seed() -> laravel::Result<Value> {
    let alice = create!(User { email: "alice@x.test", name: "Alice" }).await?;
    let bob = create!(User { email: "bob@x.test", name: "Bob" }).await?;

    create!(Post { user: &alice, title: "A1", body: "b", votes: 5, published_at: ts("2026-01-01T00:00:00Z") }).await?;
    create!(Post { user: &alice, title: "A2", body: None, votes: 20, published_at: ts("2026-02-01T00:00:00Z") }).await?;
    create!(Post { user: &alice, title: "A3", body: "b", votes: 30, published_at: None }).await?;
    create!(Post { user: &bob, title: "B1", body: None, votes: 15, published_at: ts("2026-03-01T00:00:00Z") }).await?;

    Ok(json!({ "users": [alice.id, bob.id] }))
}

/// 3.
pub async fn find() -> laravel::Result<Value> {
    let by_pk = User::find(1).await?;
    let by_email = User::first_where(User::email.eq("bob@x.test")).await?;
    Ok(json!({
        "by_pk": by_pk.map(|u| u.email),
        "by_email": by_email.map(|u| u.id),
    }))
}

/// 4.
pub async fn filter() -> laravel::Result<Value> {
    let posts = Post::query()
        .filter(Post::votes.gt(10) & Post::published_at.is_not_null())
        .order_by(Post::published_at.desc())
        .limit(10)
        .get()
        .await?;
    Ok(json!(posts.iter().map(|p| &p.title).collect::<Vec<_>>()))
}

/// 5.
pub async fn update() -> laravel::Result<Value> {
    let mut post = Post::first_where(Post::title.eq("A1")).await?.expect("A1");
    crate::take_sql(); // only the UPDATE is of interest
    update!(post { title: "A1-edited" }).await?;
    Ok(json!(post.title))
}

/// 6.
pub async fn eager() -> laravel::Result<Value> {
    let users = User::query()
        .with(User::posts.query(|posts| posts.order_by(Post::title)))
        .order_by(User::id)
        .get()
        .await?;
    let posts = Post::query().with(Post::user).order_by(Post::id).get().await?;

    let users: Vec<Value> = users
        .iter()
        .map(|u| json!({ "email": u.email, "posts": u.posts.iter().map(|p| &p.title).collect::<Vec<_>>() }))
        .collect();
    let posts: Vec<Value> = posts
        .iter()
        .map(|p| json!({ "title": p.title, "user_email": p.user.email }))
        .collect();
    Ok(json!({ "users": users, "posts": posts }))
}

/// 7. Model queries can't `select` (docs/models.md: "model queries always select all
/// columns"), so the GROUP BY goes through `db::table` with the typed columns.
pub async fn count() -> laravel::Result<Value> {
    let rows: Vec<(i64, i64)> = db::table("posts")
        .select((Post::user_id, col("*").count().alias("n")))
        .group_by([Post::user_id])
        .order_by(Post::user_id)
        .get()
        .await?;
    Ok(json!(rows.into_iter().map(|(u, n)| json!({ "user_id": u, "posts": n })).collect::<Vec<_>>()))
}

/// 8.
pub async fn paginate() -> laravel::Result<Value> {
    let page = Post::query().order_by(Post::id).paginate(2).page(Some(2)).await?;
    Ok(json!({
        "titles": page.items().iter().map(|p| &p.title).collect::<Vec<_>>(),
        "total": page.total(),
    }))
}

/// 9.
pub async fn txn() -> laravel::Result<Value> {
    let result: laravel::Result<()> = db::transaction(async |_tx| {
        let carol = create!(User { email: "carol@x.test", name: "Carol" }).await?;
        create!(Post { user: &carol, title: "C1", body: None, votes: 1, published_at: None }).await?;
        Err(laravel::Error::msg("rollback please"))
    })
    .await;
    let carol = User::first_where(User::email.eq("carol@x.test")).await?;
    let c1 = Post::first_where(Post::title.eq("C1")).await?;
    assert!(result.is_err() && carol.is_none() && c1.is_none());
    Ok(json!({ "error": result.unwrap_err().to_string(), "carol_exists": carol.is_some(), "post_exists": c1.is_some() }))
}

/// 10.
pub async fn delete() -> laravel::Result<Value> {
    let b1 = Post::first_where(Post::title.eq("B1")).await?.expect("B1");
    b1.delete().await?;
    Ok(json!(Post::query().count().await?))
}
