use loco_rs::testing::prelude::*;
use reference_spa::{app::App, models::posts::Post};

#[tokio::test]
async fn listed_filters_by_status() {
    let app = boot_test::<App>().await.unwrap();

    app.scope(async {
        let post = Post::new()
            .set(Post::title, "one")
            .set(Post::content, "body")
            .set(Post::status, "draft")
            .set(Post::price, Decimal::ZERO)
            .set(Post::published_at, None)
            .create()
            .await
            .unwrap();

        assert_eq!(
            Post::listed(Some("draft")).all().await.unwrap()[0].id,
            post.id
        );
        assert!(Post::listed(Some("published"))
            .all()
            .await
            .unwrap()
            .is_empty());
    })
    .await;
}
