#[path = "../support/mod.rs"]
mod support;

use loco_rs::prelude::*;
use orm_blog::{jobs::reading_time_job::ReadingTimeJob, models::post::Post};
use support::{draft, user};

#[tokio::test]
async fn sets_the_reading_time() {
    support::with_app(async |ctx| {
        let ada = user("Ada").await;
        let post = draft(&ada, "Words", &[]).await;
        assert_eq!(post.reading_minutes, None);

        ReadingTimeJob::perform_now(ctx, post.clone())
            .await
            .unwrap();
        assert_eq!(Post::find(post.id).await.unwrap().reading_minutes, Some(1));
    })
    .await;
}

#[tokio::test]
async fn fails_for_a_missing_post() {
    support::with_app(async |ctx| {
        let ada = user("Ada").await;
        let post = draft(&ada, "Gone", &[]).await;
        post.clone().destroy().await.unwrap();
        let res = ReadingTimeJob::perform_later(ctx, &post).await;
        assert!(res.is_err());
    })
    .await;
}

#[tokio::test]
async fn perform_later_runs_in_the_foreground_in_tests() {
    support::with_app(async |ctx| {
        let ada = user("Ada").await;
        let post = draft(&ada, "Later", &[]).await;
        ReadingTimeJob::perform_later(ctx, &post).await.unwrap();
        assert_eq!(Post::find(post.id).await.unwrap().reading_minutes, Some(1));
    })
    .await;
}
