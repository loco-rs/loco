// p1: filter `votes` (i64) against a string value.
use bench_toasty::models::Post;
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, _) = bench_toasty::probe_db().await?;
    let r = Post::filter(Post::fields().votes().gt("10")).exec(&mut db).await?;
    println!("{}", r.len());
    Ok(())
}
