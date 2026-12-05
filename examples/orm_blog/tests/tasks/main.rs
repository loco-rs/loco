#[path = "../support/mod.rs"]
mod support;

use loco_rs::prelude::*;
use orm_blog::{
    app::App,
    models::{posts::Post, tags::Tag, users::User},
    tasks::{prune_drafts::PruneDrafts, seed_blog::SeedBlog},
};
use serial_test::serial;
use support::{draft, user};

#[tokio::test]
#[serial]
async fn prune_drafts_task() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    ctx.clock.freeze();
    draft(&ctx.db, &ada, "Stale", &[]).await;
    ctx.clock.travel(chrono::Duration::days(10));
    draft(&ctx.db, &ada, "Recent", &[]).await;

    let vars = task::Vars::from_cli_args(vec![("days".to_string(), "5".to_string())]);
    PruneDrafts.run(ctx, &vars).await.unwrap();
    assert_eq!(Post::query().count(&ctx.db).await.unwrap(), 1);

    // Not a number: an error, nothing deleted.
    let bad = task::Vars::from_cli_args(vec![("days".to_string(), "soon".to_string())]);
    assert!(PruneDrafts.run(ctx, &bad).await.is_err());
    assert_eq!(Post::query().count(&ctx.db).await.unwrap(), 1);
    ctx.clock.travel_back();
}

#[tokio::test]
#[serial]
async fn seed_task_is_idempotent() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    SeedBlog.run(ctx, &task::Vars::default()).await.unwrap();
    SeedBlog.run(ctx, &task::Vars::default()).await.unwrap();
    assert_eq!(User::query().count(&ctx.db).await.unwrap(), 2);
    assert_eq!(Post::query().count(&ctx.db).await.unwrap(), 4);
    assert_eq!(Tag::query().count(&ctx.db).await.unwrap(), 2);
}
