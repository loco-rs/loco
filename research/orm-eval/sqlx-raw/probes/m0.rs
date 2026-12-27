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
    // m0: control -- a correct query_as! must compile against DATABASE_URL
    let r = sqlx::query_as!(Post, "SELECT id, user_id, title, body, votes, published_at as \"published_at: DateTime<Utc>\", created_at as \"created_at: DateTime<Utc>\", updated_at as \"updated_at: DateTime<Utc>\" FROM posts WHERE votes > ?", 10_i64).fetch_all(&db).await;
    println!("m0 => {:?}", r.map(|v| v.into_iter().map(|p| p.title).collect::<Vec<_>>()));
    Ok(())
}
