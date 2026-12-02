// p6: assign None to the non-null `title`.
#[tokio::main]
async fn main() -> toasty::Result<()> {
    let (mut db, mut p) = bench_toasty::probe_db().await?;
    toasty::update!(p { title: Option::<String>::None }).exec(&mut db).await?;
    println!("title after update = {:?}", p.title);
    Ok(())
}
