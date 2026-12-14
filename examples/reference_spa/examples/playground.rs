#[allow(unused_imports)]
use loco_rs::{cli::playground, prelude::*};
use reference_spa::app::App;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let _ctx = playground::<App>().await?;

    // let users = reference_spa::models::users::User::query().all(&_ctx.db).await?;
    // println!("{users:?}");
    println!("welcome to playground. edit me at `examples/playground.rs`");

    Ok(())
}
