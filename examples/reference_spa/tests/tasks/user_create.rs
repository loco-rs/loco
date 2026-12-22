use loco_rs::boot::{create_context, run_task};
use loco_rs::testing::prelude::*;
use loco_rs::{config::WorkerMode, environment::Environment, orm::Required, task};
use reference_spa::{app::App, models::users::User};

const VARS: [(&str, &str); 3] = [
    ("email", "test@example.com"),
    ("name", "Test User"),
    ("password", "securepassword"),
];

#[tokio::test]
async fn test_can_run_user_create() {
    let app = boot_test::<App>().await.unwrap();
    app.scope(async {
        let email = "test@example.com";
        assert!(User::find_by_email(email).await.required().is_err());

        app.run_task("user:create", &VARS).await.unwrap();

        app.assert_emails(1);
        assert!(User::find_by_email(email).await.required().is_ok());
    })
    .await;
}

#[tokio::test]
async fn test_user_email_already_exists() {
    let app = boot_test::<App>().await.unwrap();

    let err = app
        .run_task(
            "user:create",
            &[
                ("email", "user1@example.com"),
                ("name", "Test User"),
                ("password", "securepassword"),
            ],
        )
        .await
        .expect_err("the email is taken");

    assert_eq!(
        err.to_string(),
        "Failed to create user. err: Entity already exists"
    );
    app.assert_no_emails();
}

/// `cargo loco task` boots with `create_context` and builds no router. The
/// welcome mail links to `auth::verify` with `ctx.url_for`, so the route
/// table has to be filled there too.
#[tokio::test]
async fn test_user_create_from_a_task_context() {
    // Committed, on a database of its own, which the second context opens too.
    let app = boot_test::<App>().isolated().await.unwrap();
    // A test app queues on an in-memory queue; this context runs jobs inline instead.
    let mut config = app.ctx.config.clone();
    config.workers.mode = WorkerMode::ForegroundBlocking;
    let ctx = create_context::<App>(&Environment::Test, config)
        .await
        .unwrap();

    let vars = task::Vars::from_cli_args(
        VARS.map(|(key, value)| (key.to_string(), value.to_string()))
            .to_vec(),
    );
    run_task::<App>(&ctx, Some(&"user:create".to_string()), &vars)
        .await
        .unwrap();

    assert_eq!(ctx.mailer.deliveries().count, 1);
}
