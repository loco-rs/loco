// p2: filter on a column that does not exist on posts.
use bench_toasty::models::Post;
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, _) = bench_toasty::probe_db().await?;
    let r = Post::filter(Post::fields().subject().eq("x")).exec(&mut db).await?;
    println!("{}", r.len());
    Ok(())
}
