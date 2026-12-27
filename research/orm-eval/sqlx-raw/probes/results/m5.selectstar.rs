use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    let post = sqlx::query_as!(Post, "SELECT * FROM posts WHERE id = 1").fetch_one(&db).await?;
    println!("m5 => {}", post.user.email);
    Ok(())
}
