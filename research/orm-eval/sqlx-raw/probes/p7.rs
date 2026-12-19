use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    // p7: published_at (timestamp) compared with an integer
    let r: Result<Vec<Post>, _> = sqlx::query_as("SELECT * FROM posts WHERE published_at > ? ORDER BY id").bind(1_i64).fetch_all(&db).await;
    println!("p7 => {:?}", r.map(|v| v.into_iter().map(|p| p.title).collect::<Vec<_>>()));
    Ok(())
}
