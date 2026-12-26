use {{settings.module_name}}::app::App;

use loco_rs::testing::prelude::*;
use serde_json::{json, Value};
{%- if settings.auth %}

use super::prepare_data;
{%- endif %}

/// Sends the form and returns the page the redirect leads to.
async fn greet(app: &TestApp, name: &str) -> Value {
    let res = app
        .request
        .post("/greetings")
        .json(&json!({ "name": name }))
        .await;
    res.assert_status(StatusCode::FOUND);
    res.assert_header("location", "/");

    let res = app.request.get("/").add_cookies(res.cookies()).await;
    res.assert_status_ok();
    inertia_page(&res)
}

#[tokio::test]
async fn shows_the_home_page() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app.request.get("/").await;

    res.assert_status_ok();
    let page = inertia_page(&res);
    assert_eq!(page["component"], "Home");
    assert!(page["props"]["server_time"].is_string());
    assert_eq!(page["props"]["errors"], json!({}));
    Ok(())
}

{%- if settings.auth %}

#[tokio::test]
async fn shares_the_signed_in_user() -> Result<()> {
    let mut app = boot_test::<App>().await?;

    let page = inertia_page(&app.request.get("/").await);
    assert_eq!(page["props"]["user"], Value::Null);

    let user = prepare_data::sign_in_ann(&mut app).await?;
    let page = inertia_page(&app.request.get("/").await);
    assert_eq!(page["props"]["user"], json!({ "email": user.email }));
    Ok(())
}
{%- endif %}

#[tokio::test]
async fn greets_a_valid_name() -> Result<()> {
    let app = boot_test::<App>().await?;

    let page = greet(&app, "Ferris").await;

    assert_eq!(page["flash"]["notice"], "Hello, Ferris!");
    assert_eq!(page["props"]["errors"], json!({}));
    Ok(())
}

#[tokio::test]
async fn shows_the_errors_of_an_invalid_name() -> Result<()> {
    let app = boot_test::<App>().await?;

    let page = greet(&app, "F").await;

    assert_eq!(
        page["props"]["errors"],
        json!({ "name": "must be 2 to 50 characters long" })
    );
    Ok(())
}

/// `router.reload({ only: ['server_time'] })` in the page.
#[tokio::test]
async fn reloads_only_the_server_time() -> Result<()> {
    let app = boot_test::<App>().await?;
    let version = inertia_page(&app.request.get("/").await)["version"].clone();

    let res = app
        .request
        .get("/")
        .add_header("x-inertia", "true")
        .add_header("x-inertia-version", version.as_str().unwrap_or_default())
        .add_header("x-inertia-partial-component", "Home")
        .add_header("x-inertia-partial-data", "server_time")
        .await;

    res.assert_status_ok();
    res.assert_header("x-inertia", "true");
    assert!(res.json::<Value>()["props"]["server_time"].is_string());
    Ok(())
}
