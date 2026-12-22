use super::prepare_data;
use rest_api::app::App;
use loco_rs::testing::prelude::*;

fn payload() -> serde_json::Value {
    serde_json::json!({
        "title": "sample",
        "content": "sample",
    })
}

#[tokio::test]
async fn list_responds_ok() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    let res = app.request.get("/api/posts").await;

    res.assert_status_ok();
    Ok(())
}

#[tokio::test]
async fn requires_a_token() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app.request.get("/api/posts").await;

    res.assert_status_unauthorized();
    Ok(())
}

#[tokio::test]
async fn missing_row_is_not_found() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    let res = app.request.get("/api/posts/999999").await;

    res.assert_status_not_found();
    Ok(())
}

#[tokio::test]
async fn create_show_update_and_remove() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    let created = app.request.post("/api/posts").json(&payload()).await;
    created.assert_status(axum::http::StatusCode::CREATED);
    let id = created.json::<serde_json::Value>()["id"].clone();
    let path = format!("/api/posts/{id}");

    let shown = app.request.get(&path).await;
    shown.assert_status_ok();
    let updated = app.request.put(&path).json(&payload()).await;
    updated.assert_status_ok();
    let removed = app.request.delete(&path).await;
    removed.assert_status(axum::http::StatusCode::NO_CONTENT);
    let gone = app.request.get(&path).await;
    gone.assert_status_not_found();
    Ok(())
}
