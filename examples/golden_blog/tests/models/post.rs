use blog::{
    app::App,
    models::{post::Post, user::User},
};
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn publishing_a_draft_lists_it() -> loco_rs::Result<()> {
    let app = boot_test::<App>().await?; // new
    app.ctx
        .db
        .scope(async {
            let ann = app.fixture::<User>("ann").await?;
            let draft = Post::draft(&ann, "Draft", "Second").await?;
            assert_eq!(Post::published().count().await?, 1); // the `hello` fixture

            let post = draft.publish().await?;

            assert!(post.published_at.is_some());
            assert_eq!(Post::published().count().await?, 2);
            Ok(())
        })
        .await
}
