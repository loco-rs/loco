use sqlx_raw_bench::{models::Post, open_fresh, scenario};
#[allow(unused_imports)]
use sqlx::Row;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/probe.db").await?;
    scenario::migrate(&db).await?;
    scenario::seed(&db).await?;
    // p6: assign NULL to the non-null title (struct field is String, so bind None directly)
    let r = sqlx::query("UPDATE posts SET title = ? WHERE id = 1").bind(None::<String>).execute(&db).await;
    println!("p6 => {:?}", r.map(|x| x.rows_affected()));
    Ok(())
}
