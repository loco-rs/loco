#[allow(unused_imports)]
use loco_rs::{cli::playground, prelude::*};
use reference_spa::app::App;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let _ctx = playground::<App>().await?;

    // let users = reference_spa::models::user::User::query().on(&_ctx.db).all().await?;
    // println!("{users:?}");
    println!("welcome to playground. edit me at `examples/playground.rs`");

    Ok(())
}
