// p5: read a post's user relation without having loaded it.
use bench_toasty::models::Post;
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, p) = bench_toasty::probe_db().await?;
    let post = Post::get_by_id(&mut db, &p.id).await?;
    println!("{}", post.user.get().email);
    Ok(())
}
