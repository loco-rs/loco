use loco_rs::{boot::run_task, task, testing::prelude::*};
use {{settings.module_name}}::{app::App, models::user::User};
use serial_test::serial;

fn args(email: &str) -> task::Vars {
    task::Vars::from_cli_args(vec![
        ("email".to_string(), email.to_string()),
        ("password".to_string(), "securepassword".to_string()),
    ])
}

#[tokio::test]
#[serial]
async fn creates_a_user_who_can_sign_in() {
    let boot = crate::support::boot_test().await.unwrap();
    let task = "user:create".to_string();

    run_task::<App>(&boot.app_context, Some(&task), &args("test@example.com"))
        .await
        .unwrap();

    let user = crate::support::scoped(&boot, User::find_by_email("test@example.com"))
        .await
        .unwrap()
        .unwrap();
    assert!(user.authenticate("securepassword"));
}

#[tokio::test]
#[serial]
async fn refuses_an_email_that_is_taken() {
    let boot = crate::support::boot_test().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();
    let task = "user:create".to_string();

    let err = run_task::<App>(&boot.app_context, Some(&task), &args("user1@example.com"))
        .await
        .unwrap_err();

    assert!(err.to_string().contains("already been taken"), "{err}");
}
