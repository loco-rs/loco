use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    // p4: create a post without the required title
    let r: Result<Post, _> = sqlx::query_as("INSERT INTO posts (user_id, votes, created_at, updated_at) VALUES (?, ?, ?, ?) RETURNING *")
        .bind(1_i64).bind(0_i64).bind(chrono::Utc::now()).bind(chrono::Utc::now()).fetch_one(&db).await;
    println!("p4 => {:?}", r.map(|p| p.id));
    Ok(())
}
