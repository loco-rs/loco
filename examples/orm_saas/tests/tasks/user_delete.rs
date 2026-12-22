use loco_rs::testing::prelude::*;
use orm_saas::{app::App, models::users::User};

#[tokio::test]
async fn can_run_user_delete_by_pid() {
    let app = boot_test::<App>().await.unwrap();
    let user = app.fixture::<User>("user1").await.unwrap();
    let pid = user.pid.to_string();

    app.run_task("user:delete", &[("pid", &pid), ("force", "true")])
        .await
        .unwrap();

    app.scope(async {
        assert!(User::find_by_pid(&pid).await.is_err());
    })
    .await;
}
