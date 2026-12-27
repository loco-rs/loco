use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    // p3: users.email used on posts without a join
    let r: Result<Vec<Post>, _> = sqlx::query_as("SELECT * FROM posts WHERE users.email = ?").bind("bob@x.test").fetch_all(&db).await;
    println!("p3 => {:?}", r.map(|v| v.len()));
    Ok(())
}
