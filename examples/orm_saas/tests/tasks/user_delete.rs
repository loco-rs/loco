use loco_rs::{task, testing::prelude::*};
use orm_saas::{
    app::App,
    models::users::{RegisterParams, User},
};

use loco_rs::boot::run_task;
use serial_test::serial;

#[tokio::test]
#[serial]
async fn can_run_user_delete_by_pid() {
    let boot = crate::support::boot_test().await.unwrap();

    let user = User::create_with_password(
        &RegisterParams {
            email: "test@example.com".to_string(),
            password: "securepassword".to_string(),
            name: "Test User".to_string(),
        },
        &boot.app_context.db,
    )
    .await
    .unwrap();

    let pid = user.pid;

    let vars = task::Vars::from_cli_args(vec![
        ("pid".to_string(), pid.to_string()),
        ("force".to_string(), "true".to_string()),
    ]);

    run_task::<App>(&boot.app_context, Some(&"user:delete".to_string()), &vars)
        .await
        .unwrap();

    let user = User::find_by_pid(&pid.to_string(), &boot.app_context.db).await;
    assert!(user.is_err());
}
