#[path = "../support/mod.rs"]
mod support;

use loco_rs::prelude::*;
use orm_blog::{
    models::{post::Post, tag::Tag, user::User},
    tasks::{prune_drafts::PruneDrafts, seed_blog::SeedBlog},
};
use support::{draft, user};

#[tokio::test]
async fn prune_drafts_task() {
    support::with_app(async |ctx| {
        let ada = user("Ada").await;
        ctx.clock.freeze();
        draft(&ada, "Stale", &[]).await;
        ctx.clock.travel(chrono::Duration::days(10));
        draft(&ada, "Recent", &[]).await;

        let vars = task::Vars::from_cli_args(vec![("days".to_string(), "5".to_string())]);
        PruneDrafts.run(ctx, &vars).await.unwrap();
        assert_eq!(Post::query().count().await.unwrap(), 1);

        // Not a number: an error, nothing deleted.
        let bad = task::Vars::from_cli_args(vec![("days".to_string(), "soon".to_string())]);
        assert!(PruneDrafts.run(ctx, &bad).await.is_err());
        assert_eq!(Post::query().count().await.unwrap(), 1);
        ctx.clock.travel_back();
    })
    .await;
}

#[tokio::test]
async fn seed_task_is_idempotent() {
    support::with_app(async |ctx| {
        SeedBlog.run(ctx, &task::Vars::default()).await.unwrap();
        SeedBlog.run(ctx, &task::Vars::default()).await.unwrap();
        assert_eq!(User::query().count().await.unwrap(), 2);
        assert_eq!(Post::query().count().await.unwrap(), 4);
        assert_eq!(Tag::query().count().await.unwrap(), 2);
    })
    .await;
}
