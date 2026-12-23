use app::{app::App, models::user::User};
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn an_api_key_identifies_the_caller() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    app.scope(async {
        ann.change()
            .set(User::name, "Ann".to_string())
            .set(User::api_key, "ann-key".to_string())
            .update()
            .await
    })
    .await?;

    let response = app
        .request
        .get("/api/machine/whoami")
        .authorization_bearer("ann-key")
        .await;

    assert_eq!(response.status_code(), 200);
    let body = response.text();
    assert!(body.contains("Ann"), "{body}");
    assert!(!body.contains("ann-key"), "response leaks the key");
    assert!(!body.contains("password"), "response leaks the password");
    Ok(())
}

#[tokio::test]
async fn whoami_refuses_a_caller_without_a_valid_key() -> Result<()> {
    let app = boot_test::<App>().await?;

    let response = app.request.get("/api/machine/whoami").await;
    assert_eq!(response.status_code(), 401);

    let response = app
        .request
        .get("/api/machine/whoami")
        .authorization_bearer("nope")
        .await;
    assert_eq!(response.status_code(), 401);
    Ok(())
}
