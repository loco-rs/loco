use super::prepare_data;
use rest_api::app::App;
use loco_rs::testing::prelude::*;
use serde_json::json;

fn payload() -> serde_json::Value {
    let fields: Vec<(&str, serde_json::Value)> = vec![
        ("title", json!("sample")),
        ("content", json!("sample")),
    ];
    fields.into_iter().collect()
}

/// The JSON of a row made from `payload()`: every key is there, and no other.
fn assert_is_payload(body: &serde_json::Value) {
    let mut expected = payload();
    let made = ["id", "created_at", "updated_at"];
    for key in made {
        assert!(!body[key].is_null(), "no `{key}` in {body}");
        expected[key] = body[key].clone();
    }
    assert_eq!(body, &expected);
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
async fn requires_a_sign_in() -> Result<()> {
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
    created.assert_status(StatusCode::CREATED);
    assert_is_payload(&created.json());
    let path = created.header("location").to_str().unwrap().to_string();

    let shown = app.request.get(&path).await;
    shown.assert_status_ok();
    assert_is_payload(&shown.json());
    let updated = app.request.put(&path).json(&payload()).await;
    updated.assert_status_ok();
    assert_is_payload(&updated.json());
    let removed = app.request.delete(&path).await;
    removed.assert_status(StatusCode::NO_CONTENT);
    let gone = app.request.get(&path).await;
    gone.assert_status_not_found();
    Ok(())
}
