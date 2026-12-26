use app::app::App;
use loco_rs::testing::prelude::*;

use super::prepare_data;

#[tokio::test]
async fn can_search_users() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    prepare_data::sign_in_ann(&mut app).await?;

    let response = app.request.get("/api/users/search?q=ann").await;

    assert_eq!(response.status_code(), 200);
    let body = response.json::<serde_json::Value>();
    assert_eq!(
        body["results"].as_array().map(Vec::len),
        Some(1),
        "response is a pager envelope holding the match"
    );
    // The projection must never carry credentials, whatever the match set.
    let raw = body.to_string();
    assert!(!raw.contains("password"), "response leaks password");
    Ok(())
}

#[tokio::test]
async fn search_requires_authentication() -> Result<()> {
    let app = boot_test::<App>().await?;
    let response = app.request.get("/api/users/search?q=ann").await;
    assert_eq!(response.status_code(), 401);
    Ok(())
}
