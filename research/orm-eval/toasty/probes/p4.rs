// p4: create a post without the required `title`.
use bench_toasty::models::Post;
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, p) = bench_toasty::probe_db().await?;
    let r = toasty::create!(Post { user_id: p.user_id, votes: 1_i64 }).exec(&mut db).await?;
    println!("created id={} title={:?}", r.id, r.title);
    Ok(())
}
