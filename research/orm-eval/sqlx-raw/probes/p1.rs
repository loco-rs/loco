use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    // p1: votes compared with a string value
    let r: Result<Vec<Post>, _> = sqlx::query_as("SELECT * FROM posts WHERE votes > ?").bind("10").fetch_all(&db).await;
    println!("p1 => {:?}", r.map(|v| v.into_iter().map(|p| p.title).collect::<Vec<_>>()));
    Ok(())
}
