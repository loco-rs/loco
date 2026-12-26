use chrono::{DateTime, Utc};
use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    let now = chrono::Utc::now();
    let r = sqlx::query_as!(Post, "INSERT INTO posts (user_id, votes, created_at, updated_at) VALUES (?, ?, ?, ?) RETURNING id as \"id!\", user_id, title, body, votes, published_at as \"published_at: DateTime<Utc>\", created_at as \"created_at: DateTime<Utc>\", updated_at as \"updated_at: DateTime<Utc>\"", 1_i64, 0_i64, now, now).fetch_one(&db).await;
    println!("m4 => {:?}", r.map(|p| p.id));
    Ok(())
}
