// p6 variant: create builder setter with None for non-null `title`.
use bench_toasty::models::Post;
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, p) = bench_toasty::probe_db().await?;
    let r = Post::create().user_id(p.user_id).title(Option::<String>::None).exec(&mut db).await?;
    println!("created title={:?}", r.title);
    Ok(())
}
