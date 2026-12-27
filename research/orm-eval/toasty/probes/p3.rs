// p3: filter posts with a column of users, no join.
use bench_toasty::models::{Post, User};
#[tokio::main]
async fn main() -> toasty::Result<()> {
    bench_toasty::sqllog::install();
    let (mut db, _) = bench_toasty::probe_db().await?;
    bench_toasty::sqllog::take();
    // The only post's user has email "a@x.test", so a correct join would return 1 row.
    let r = Post::filter(User::fields().email().eq("a@x.test")).exec(&mut db).await?;
    println!("rows={}", r.len());
    println!("sql={:?}", bench_toasty::sqllog::take());
    Ok(())
}
