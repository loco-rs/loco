use blog::{
    app::App,
    models::{post::Post, user::User},
};
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn publishes_the_post_with_the_id() -> loco_rs::Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    let draft = app.scope(Post::draft(&ann, "Draft", "Second")).await?;

    app.run_task("posts:publish", &[("id", &draft.id.to_string())])
        .await?;

    let post = app.scope(Post::published().find(draft.id)).await?;
    assert_eq!(post.title, "Draft");
    Ok(())
}
