use {{settings.module_name}}::{app::App, models::user::User};

use loco_rs::testing::prelude::*;

const ARGS: [(&str, &str); 2] = [
    ("email", "test@example.com"),
    ("password", "securepassword"),
];

#[tokio::test]
async fn creates_a_user_who_can_sign_in() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.run_task("user:create", &ARGS).await?;

    let user = app.scope(User::find_by_email("test@example.com")).await?;
    assert!(user.expect("the user").authenticate("securepassword"));
    Ok(())
}

#[tokio::test]
async fn refuses_an_email_that_is_taken() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;

    let err = app
        .run_task(
            "user:create",
            &[("email", &ann.email), ("password", "securepassword")],
        )
        .await
        .unwrap_err();

    assert!(err.to_string().contains("already been taken"), "{err}");
    Ok(())
}
