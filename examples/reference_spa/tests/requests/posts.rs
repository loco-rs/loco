use super::prepare_data;
use loco_rs::testing::prelude::*;
use reference_spa::{app::App, models::post::Post};
use serde_json::json;

fn payload() -> serde_json::Value {
    let fields: Vec<(&str, serde_json::Value)> = vec![
        ("title", json!("sample")),
        ("content", json!("sample")),
        ("status", json!("draft")),
        ("price", json!("0.0001")),
        ("published_at", json!("2024-02-29T12:30:00Z")),
    ];
    fields.into_iter().collect()
}

/// The JSON of a row made from `payload()`: every key is there, and no other.
fn assert_is_payload(body: &serde_json::Value) {
    let mut expected = payload();
    for key in ["id", "created_at", "updated_at"] {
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

/// Creates `count` drafts through the API, in place of the fixtures.
async fn seed_posts(app: &TestApp, count: usize) -> Result<()> {
    app.scope(async { Post::query().all_rows().delete_all().await })
        .await?;
    for i in 0..count {
        let mut post = payload();
        post["title"] = json!(format!("post {i}"));
        let res = app.request.post("/api/posts").json(&post).await;
        res.assert_status(StatusCode::CREATED);
    }
    Ok(())
}

/// The shape of the list is the contract the frontend consumes
/// (`frontend/src/pager.ts`): the rows under `results`, the rest under
/// `pagination`.
#[tokio::test]
async fn list_answers_with_the_page_envelope() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;
    seed_posts(&app, 3).await?;

    let body: serde_json::Value = app.request.get("/api/posts").await.json();

    assert_eq!(body["results"].as_array().map(Vec::len), Some(3));
    assert_eq!(body["pagination"]["page"], 1);
    assert_eq!(body["pagination"]["page_size"], 25);
    assert_eq!(body["pagination"]["total_pages"], 1);
    assert_eq!(body["pagination"]["total_items"], 3);
    Ok(())
}

#[tokio::test]
async fn list_paginates() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;
    seed_posts(&app, 3).await?;

    let res = app.request.get("/api/posts?page=2&page_size=2").await;

    let body: serde_json::Value = res.json();
    assert_eq!(body["results"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["results"][0]["title"], "post 2");
    assert_eq!(body["pagination"]["page"], 2);
    assert_eq!(body["pagination"]["page_size"], 2);
    assert_eq!(body["pagination"]["total_pages"], 2);
    assert_eq!(body["pagination"]["total_items"], 3);
    Ok(())
}

/// The filter and the flattened `PaginationQuery` have to survive
/// `#[serde(flatten)]` together.
#[tokio::test]
async fn list_filters_and_paginates_together() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;
    seed_posts(&app, 3).await?;

    let drafts = "/api/posts?status=draft&page=1&page_size=2";
    let body: serde_json::Value = app.request.get(drafts).await.json();
    assert_eq!(body["results"].as_array().map(Vec::len), Some(2));
    assert_eq!(body["pagination"]["page_size"], 2);
    assert_eq!(body["pagination"]["total_items"], 3);

    // A filter that matches nothing still answers with a whole envelope.
    let res = app.request.get("/api/posts?status=published").await;
    let body: serde_json::Value = res.json();
    assert_eq!(body["results"].as_array().map(Vec::len), Some(0));
    assert_eq!(body["pagination"]["total_items"], 0);
    Ok(())
}

/// An anonymous caller cannot tell which ids exist.
#[tokio::test]
async fn a_missing_post_needs_a_sign_in_first() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    let res = app.request.get("/api/posts/9999").await;
    res.assert_status_unauthorized();

    prepare_data::sign_in_ann(&mut app).await?;
    let res = app.request.get("/api/posts/9999").await;
    res.assert_status_not_found();
    assert_eq!(res.json::<serde_json::Value>()["error"], "not_found");
    Ok(())
}
