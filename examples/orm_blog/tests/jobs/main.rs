#[path = "../support/mod.rs"]
mod support;

use loco_rs::prelude::*;
use orm_blog::{jobs::reading_time_job::ReadingTimeJob, models::posts::Post};
use support::{draft, user};

#[tokio::test]
async fn sets_the_reading_time() {
    let boot = support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    let post = draft(&ctx.db, &ada, "Words", &[]).await;
    assert_eq!(post.reading_minutes, None);

    ReadingTimeJob::perform_now(ctx, post.clone())
        .await
        .unwrap();
    assert_eq!(
        Post::find(post.id)
            .on(&ctx.db)
            .await
            .unwrap()
            .reading_minutes,
        Some(1)
    );
}

#[tokio::test]
async fn fails_for_a_missing_post() {
    let boot = support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    let post = draft(&ctx.db, &ada, "Gone", &[]).await;
    post.clone().destroy().on(&ctx.db).await.unwrap();
    let res = ReadingTimeJob::perform_later(ctx, &post).await;
    assert!(res.is_err());
}

#[tokio::test]
async fn perform_later_runs_in_the_foreground_in_tests() {
    let boot = support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    let post = draft(&ctx.db, &ada, "Later", &[]).await;
    ReadingTimeJob::perform_later(ctx, &post).await.unwrap();
    assert_eq!(
        Post::find(post.id)
            .on(&ctx.db)
            .await
            .unwrap()
            .reading_minutes,
        Some(1)
    );
}
