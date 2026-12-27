use reference_spa::app::App;
use reference_spa::models::post::{Post, PostStatus};

use loco_rs::testing::prelude::*;

/// The `Post` model matches the table its migration created.
///
/// Counting rows runs a query over the table, which fails if the migration
/// never ran or the model and the schema disagree: a renamed column, a type
/// that does not round-trip. Extend it as the model grows.
#[tokio::test]
async fn can_query_posts() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.scope(async { Post::count().await }).await?;
    Ok(())
}

#[tokio::test]
async fn listed_filters_by_status() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.scope(async {
        // In place of the fixtures.
        Post::query().all_rows().delete_all().await?;
        let post = Post::new()
            .set(Post::title, "one")
            .set(Post::content, "body")
            .set(Post::status, PostStatus::Draft)
            .set(Post::price, Decimal::ZERO)
            .set(Post::published_at, None)
            .create()
            .await?;

        let drafts = Post::listed(Some(PostStatus::Draft)).all().await?;
        assert_eq!(drafts[0].id, post.id);
        let published = Post::listed(Some(PostStatus::Published)).all().await?;
        assert!(published.is_empty());
        Ok::<_, loco_rs::Error>(())
    })
    .await?;
    Ok(())
}
