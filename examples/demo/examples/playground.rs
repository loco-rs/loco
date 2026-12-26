use demo::app::App;
#[allow(unused_imports)]
use loco_rs::{cli::playground, prelude::*};

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let _ctx = playground::<App>().await?;

    // let users = demo::models::user::User::query().on(&_ctx.db).all().await?;
    // println!("{users:?}");
    println!("welcome to playground. edit me at `examples/playground.rs`");

    Ok(())
}
