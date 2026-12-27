use blog::app::App;
use loco_rs::testing::prelude::*;
use serde_json::json;

#[tokio::test]
async fn a_user_signs_in_writes_a_post_and_signs_out() -> loco_rs::Result<()> {
    let app = boot_test::<App>()
        .request_config(RequestConfigBuilder::new().save_cookies(true).build())
        .await?;
    let post = json!({ "title": "New", "body": "Third" });
    assert_response(&app.request.post("/api/posts").json(&post).await, 401);

    let wrong = json!({ "email": "ann@example.com", "password": "wrong" });
    assert_response(&app.request.post("/api/session").json(&wrong).await, 401);

    let right = json!({ "email": "ann@example.com", "password": "password" });
    assert_response(&app.request.post("/api/session").json(&right).await, 204);
    assert_response(&app.request.post("/api/posts").json(&post).await, 201);

    assert_response(&app.request.delete("/api/session").await, 204);
    assert_response(&app.request.post("/api/posts").json(&post).await, 401);
    Ok(())
}
