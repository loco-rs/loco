use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    let r = sqlx::query!("UPDATE posts SET title = ? WHERE id = 1", None::<String>).execute(&db).await;
    println!("m6 => {:?}", r.map(|x| x.rows_affected()));
    Ok(())
}
