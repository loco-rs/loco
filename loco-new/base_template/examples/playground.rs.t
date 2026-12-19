#[allow(unused_imports)]
use loco_rs::{cli::playground, prelude::*};
use {{settings.module_name}}::app::App;

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let _ctx = playground::<App>().await?;

    // use {{settings.module_name}}::models::articles::Article;
    //
    // let article = Article::new()
    //     .set(Article::title, "how to build apps in 3 steps")
    //     .set(Article::content, "use Loco: https://loco.rs")
    //     .create(&_ctx.db)
    //     .await?;
    // println!("{article:?}");
    //
    // let res = Article::query().order(Article::id.asc()).all(&_ctx.db).await?;
    // println!("{res:?}");
    println!("welcome to playground. edit me at `examples/playground.rs`");

    Ok(())
}
