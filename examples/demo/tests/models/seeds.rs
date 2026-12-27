use std::path::Path;

use demo::{app::App, models::user::User};
use loco_rs::{app::Hooks, environment::Environment, testing::prelude::*};

/// Anyone can read the password of the users in `db/seeds`.
#[tokio::test]
async fn production_gets_no_sample_users() {
    let mut app = boot_test::<App>().await.unwrap();
    app.ctx.environment = Environment::Production;
    app.scope(async {
        User::query().all_rows().delete_all().await.unwrap();
        App::seed(&app.ctx, Path::new("db/seeds")).await.unwrap();
        assert_eq!(User::query().count().await.unwrap(), 0);
    })
    .await;
}
