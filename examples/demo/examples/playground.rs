use demo::app::App;
#[allow(unused_imports)]
use loco_rs::{cli::playground, prelude::*};

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let _ctx = playground::<App>().await?;

    // let users = demo::models::users::User::query().all(&_ctx.db).await?;
    // println!("{users:?}");
    println!("welcome to playground. edit me at `examples/playground.rs`");

    Ok(())
}
