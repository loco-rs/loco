#[path = "../support/mod.rs"]
mod support;

use loco_rs::prelude::*;
use orm_blog::{
    models::posts::Post,
    workers::reading_time::{PostArgs, ReadingTimeWorker},
};
use serial_test::serial;
use support::{draft, user};

#[tokio::test]
#[serial]
async fn worker_sets_the_reading_time() {
    let boot = support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    let post = draft(&ctx.db, &ada, "Words", &[]).await;
    assert_eq!(post.reading_minutes, None);

    ReadingTimeWorker::build(ctx)
        .perform(PostArgs {
            id: post.id.into_inner(),
        })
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
#[serial]
async fn worker_fails_for_a_missing_post() {
    let boot = support::boot().await;
    let res = ReadingTimeWorker::build(&boot.app_context)
        .perform(PostArgs { id: 9999 })
        .await;
    assert!(res.is_err());
}

#[tokio::test]
#[serial]
async fn perform_later_runs_in_the_foreground_in_tests() {
    let boot = support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    let post = draft(&ctx.db, &ada, "Later", &[]).await;
    ReadingTimeWorker::perform_later(
        ctx,
        PostArgs {
            id: post.id.into_inner(),
        },
    )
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
