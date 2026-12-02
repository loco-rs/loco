use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    // p5: read a post's user without loading it -- Post has no relation field
    let post: Post = sqlx::query_as("SELECT * FROM posts WHERE id = 1").fetch_one(&db).await?;
    println!("p5 => {}", post.user.email);
    Ok(())
}
