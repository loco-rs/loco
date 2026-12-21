use super::prepare_data;
use serial_test::serial;

fn payload() -> serde_json::Value {
    serde_json::json!({
        "title": "sample",
        "content": "sample",
    })
}

#[tokio::test]
#[serial]
async fn list_responds_ok() {
    crate::support::request(|request, ctx| async move {
        let user = prepare_data::init_user_login(&request, &ctx).await;
        let (key, value) = prepare_data::auth_header(&user.token);
        let path = "/api/posts";
        let response = request.get(path).add_header(key, value).await;
        assert_eq!(response.status_code(), 200);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn requires_a_token() {
    crate::support::request(|request, _ctx| async move {
        let response = request.get("/api/posts").await;
        assert_eq!(response.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn missing_row_is_not_found() {
    crate::support::request(|request, ctx| async move {
        let user = prepare_data::init_user_login(&request, &ctx).await;
        let (key, value) = prepare_data::auth_header(&user.token);
        let path = "/api/posts/999999";
        let response = request.get(path).add_header(key, value).await;
        assert_eq!(response.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn create_show_update_and_remove() {
    crate::support::request(|request, ctx| async move {
        let user = prepare_data::init_user_login(&request, &ctx).await;
        let (key, value) = prepare_data::auth_header(&user.token);

        let created = request
            .post("/api/posts")
            .add_header(key.clone(), value.clone())
            .json(&payload())
            .await;
        assert_eq!(created.status_code(), 201);
        let id = created.json::<serde_json::Value>()["id"].clone();
        let path = format!("/api/posts/{id}");

        let shown = request
            .get(&path)
            .add_header(key.clone(), value.clone())
            .await;
        assert_eq!(shown.status_code(), 200);

        let updated = request
            .put(&path)
            .add_header(key.clone(), value.clone())
            .json(&payload())
            .await;
        assert_eq!(updated.status_code(), 200);

        let removed = request
            .delete(&path)
            .add_header(key.clone(), value.clone())
            .await;
        assert_eq!(removed.status_code(), 204);

        let gone = request.get(&path).add_header(key, value).await;
        assert_eq!(gone.status_code(), 404);
    })
    .await;
}
