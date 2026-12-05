use loco_rs::prelude::*;
use orm_blog::{
    app::App,
    models::{comments::Comment, posts::Post},
};
use serial_test::serial;

use crate::support::{published, user};

#[tokio::test]
#[serial]
async fn counter_cache_and_touch_follow_the_comments() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let db = &ctx.db;
    let ada = user(db, "Ada").await;
    let bob = user(db, "Bob").await;
    let post = published(db, &ada, "Busy", &[]).await;
    assert_eq!(post.comments_count, 0);

    ctx.clock.freeze();
    ctx.clock.travel(chrono::Duration::hours(2));
    let one = Comment::add(&post, &bob, "one", db).await.unwrap();
    Comment::add(&post, &bob, "two", db).await.unwrap();
    let after = Post::find(post.id, db).await.unwrap();
    assert_eq!(after.comments_count, 2);
    assert!(after.updated_at > post.updated_at, "touch moved the post");
    assert!(!one.approved);

    one.delete(db).await.unwrap();
    assert_eq!(Post::find(post.id, db).await.unwrap().comments_count, 1);
    ctx.clock.travel_back();
}

#[tokio::test]
#[serial]
async fn approve_flips_the_flag() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let post = published(db, &ada, "P", &[]).await;
    let comment = Comment::add(&post, &ada, "x", db).await.unwrap();
    assert!(comment.approve(db).await.unwrap().approved);
    let approved = Comment::filter(Comment::approved.eq(true))
        .count(db)
        .await
        .unwrap();
    assert_eq!(approved, 1);
}
