// p7: compare `published_at` (timestamp) with an integer.
use bench_toasty::models::Post;
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, _) = bench_toasty::probe_db().await?;
    let r = Post::filter(Post::fields().published_at().gt(5)).exec(&mut db).await?;
    println!("{}", r.len());
    Ok(())
}
