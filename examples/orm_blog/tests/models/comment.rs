use loco_rs::prelude::*;
use orm_blog::models::{comment::Comment, post::Post};

use crate::support::{published, user};

#[tokio::test]
async fn counter_cache_and_touch_follow_the_comments() {
    crate::support::with_app(async |ctx| {
        let ada = user("Ada").await;
        let bob = user("Bob").await;
        let post = published(&ada, "Busy", &[]).await;
        assert_eq!(post.comments_count, 0);

        ctx.clock.freeze();
        ctx.clock.travel(chrono::Duration::hours(2));
        let one = Comment::add(&post, &bob, "one").await.unwrap();
        Comment::add(&post, &bob, "two").await.unwrap();
        let after = Post::find(post.id).await.unwrap();
        assert_eq!(after.comments_count, 2);
        assert!(after.updated_at > post.updated_at, "touch moved the post");
        assert!(!one.approved);

        one.destroy().await.unwrap();
        assert_eq!(Post::find(post.id).await.unwrap().comments_count, 1);
        ctx.clock.travel_back();
    })
    .await;
}

#[tokio::test]
async fn approve_flips_the_flag() {
    crate::support::with_app(async |_ctx| {
        let ada = user("Ada").await;
        let post = published(&ada, "P", &[]).await;
        let comment = Comment::add(&post, &ada, "x").await.unwrap();
        assert!(comment.approve().await.unwrap().approved);
        let approved = Comment::filter(Comment::approved.eq(true))
            .count()
            .await
            .unwrap();
        assert_eq!(approved, 1);
    })
    .await;
}
