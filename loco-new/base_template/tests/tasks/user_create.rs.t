use loco_rs::orm::Required;
use loco_rs::{app::Hooks, environment::Environment, task, testing::prelude::*};
use {{settings.module_name}}::{app::App, models::users::User};

use loco_rs::boot::{create_context, run_task};
use serial_test::serial;

#[tokio::test]
#[serial]
async fn test_can_run_user_create() {
    let boot = crate::support::boot_test().await.unwrap();

    let email = "test@example.com";
    let user = User::find_by_email(email, &boot.app_context.db)
        .await
        .required();
    assert!(user.is_err());

    let vars = task::Vars::from_cli_args(vec![
        ("email".to_string(), email.to_string()),
        ("name".to_string(), "Test User".to_string()),
        ("password".to_string(), "securepassword".to_string()),
    ]);
    assert!(
        run_task::<App>(&boot.app_context, Some(&"user:create".to_string()), &vars)
            .await
            .is_ok()
    );

    let deliveries = boot.app_context.mailer.as_ref().unwrap().deliveries();
    assert_eq!(deliveries.count, 1, "Exactly one email should be sent");

    let user = User::find_by_email(email, &boot.app_context.db)
        .await
        .required();
    assert!(user.is_ok());
}

#[tokio::test]
#[serial]
async fn test_user_email_already_exists() {
    let boot = crate::support::boot_test().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();

    let email = "user1@example.com";

    let vars = task::Vars::from_cli_args(vec![
        ("email".to_string(), email.to_string()),
        ("name".to_string(), "Test User".to_string()),
        ("password".to_string(), "securepassword".to_string()),
    ]);
    let err = run_task::<App>(&boot.app_context, Some(&"user:create".to_string()), &vars)
        .await
        .expect_err("err");

    assert_eq!(
        err.to_string(),
        "Failed to create user. err: Entity already exists"
    );

    let deliveries = boot.app_context.mailer.as_ref().unwrap().deliveries();
    assert_eq!(deliveries.count, 0, "No email should be sent");
}

/// `cargo loco task` boots with `create_context` and builds no router. The
/// welcome mail links to `auth::verify` with `ctx.url_for`, so the route
/// table has to be filled there too.
#[tokio::test]
#[serial]
async fn test_user_create_from_a_task_context() {
    // Migrates and resets the test database; the task gets its own context.
    let boot = crate::support::boot_test().await.unwrap();
    // The same database the boot made.
    let mut config = App::load_config(&Environment::Test).await.unwrap();
    config.database.uri = boot.app_context.config.database.uri.clone();
    let ctx = create_context::<App>(&Environment::Test, config)
        .await
        .unwrap();

    let vars = task::Vars::from_cli_args(vec![
        ("email".to_string(), "task-ctx@example.com".to_string()),
        ("name".to_string(), "Task User".to_string()),
        ("password".to_string(), "securepassword".to_string()),
    ]);
    run_task::<App>(&ctx, Some(&"user:create".to_string()), &vars)
        .await
        .unwrap();

    let deliveries = ctx.mailer.unwrap().deliveries();
    assert_eq!(deliveries.count, 1, "Exactly one email should be sent");
}
