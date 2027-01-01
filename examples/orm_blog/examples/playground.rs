use loco_rs::{cli::playground, prelude::*};
use orm_blog::{app::App, models::tag::Tag};

#[tokio::main]
async fn main() -> loco_rs::Result<()> {
    let ctx = playground::<App>().await?;

    let count = Tag::count().on(&ctx.db).await?;
    let tag = Tag::new()
        .set(Tag::name, format!("Playground {count}"))
        .set(Tag::slug, format!("playground-{count}"))
        .create()
        .on(&ctx.db)
        .await?;
    println!("{}", tag.name);

    Ok(())
}
