use loco_rs::{boot::run_task, task};
use {{settings.module_name}}::{app::App, models::user::User};
use serial_test::serial;

#[tokio::test]
#[serial]
async fn deletes_the_user_with_an_email() {
    let boot = crate::support::boot_test().await.unwrap();
    crate::support::scoped(&boot, User::register("test@example.com", "securepassword"))
        .await
        .unwrap();

    let vars = task::Vars::from_cli_args(vec![
        ("email".to_string(), "test@example.com".to_string()),
        ("force".to_string(), "true".to_string()),
    ]);
    run_task::<App>(&boot.app_context, Some(&"user:delete".to_string()), &vars)
        .await
        .unwrap();

    let user = crate::support::scoped(&boot, User::find_by_email("test@example.com"))
        .await
        .unwrap();
    assert!(user.is_none());
}
