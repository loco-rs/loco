use loco_rs::testing::prelude::*;
use loco_rs::TestServer;
use reference_spa::app::App;

use super::prepare_data;

/// Creates `count` posts through the API and returns nothing -- the point is
/// the rows, not the responses.
async fn seed_posts(request: &TestServer, token: &str, count: usize) {
    let (auth_key, auth_value) = prepare_data::auth_header(token);
    for i in 0..count {
        let response = request
            .post("/api/posts")
            .add_header(auth_key.clone(), auth_value.clone())
            .json(&serde_json::json!({
                "title": format!("post {i}"),
                "content": "body",
                "status": "draft",
                "price": "1.5",
                "published_at": null,
            }))
            .await;
        assert_eq!(
            response.status_code(),
            201,
            "seeding post {i} failed: {}",
            response.text()
        );
    }
}

/// The `list` endpoint's response shape is the contract every scaffolded
/// resource emits and the typed SPA consumes (`frontend/src/pager.ts`): the
/// framework's `Pager`, the rows under `results` and the metadata under
/// `pagination` -- pin all four of its names, not just the rows.
#[tokio::test]
async fn list_answers_with_the_page_envelope() {
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let user = prepare_data::init_user_login(request).await;
        seed_posts(request, &user.token, 3).await;

        let (auth_key, auth_value) = prepare_data::auth_header(&user.token);
        let response = request
            .get("/api/posts")
            .add_header(auth_key, auth_value)
            .await;

        assert_eq!(response.status_code(), 200, "{}", response.text());

        let body: serde_json::Value = response.json();
        assert_eq!(
            body["results"]
                .as_array()
                .expect("results is an array")
                .len(),
            3
        );
        assert_eq!(body["pagination"]["page"], 1);
        assert_eq!(
            body["pagination"]["page_size"], 25,
            "the framework's default page size"
        );
        assert_eq!(body["pagination"]["total_pages"], 1);
        assert_eq!(body["pagination"]["total_items"], 3);
    })
    .await;
}

/// `page`/`page_size` reach the paginator. This is the assertion that the
/// scaffold's old hand-rolled arithmetic and the framework's `query::paginate`
/// have to agree on: page 2 of a 2-per-page list holds the third row, and
/// `total_pages` reports 2.
#[tokio::test]
async fn list_paginates() {
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let user = prepare_data::init_user_login(request).await;
        seed_posts(request, &user.token, 3).await;

        let (auth_key, auth_value) = prepare_data::auth_header(&user.token);
        let response = request
            .get("/api/posts?page=2&page_size=2")
            .add_header(auth_key, auth_value)
            .await;

        assert_eq!(response.status_code(), 200, "{}", response.text());

        let body: serde_json::Value = response.json();
        let items = body["results"].as_array().expect("results is an array");
        assert_eq!(items.len(), 1, "page 2 of 3 rows at 2 per page holds one");
        assert_eq!(items[0]["title"], "post 2");
        assert_eq!(body["pagination"]["page"], 2);
        assert_eq!(body["pagination"]["page_size"], 2);
        assert_eq!(body["pagination"]["total_pages"], 2);
        assert_eq!(body["pagination"]["total_items"], 3);
    })
    .await;
}

/// This resource adds a `status` filter alongside the flattened
/// `PaginationQuery`. Both halves of the query string have to survive
/// `#[serde(flatten)]` together -- the filter is useless if supplying it resets
/// pagination to defaults, and vice versa.
#[tokio::test]
async fn list_filters_and_paginates_together() {
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let user = prepare_data::init_user_login(request).await;
        seed_posts(request, &user.token, 3).await;

        let (auth_key, auth_value) = prepare_data::auth_header(&user.token);
        let response = request
            .get("/api/posts?status=draft&page=1&page_size=2")
            .add_header(auth_key.clone(), auth_value.clone())
            .await;

        assert_eq!(response.status_code(), 200, "{}", response.text());

        let body: serde_json::Value = response.json();
        assert_eq!(
            body["results"]
                .as_array()
                .expect("results is an array")
                .len(),
            2
        );
        assert_eq!(
            body["pagination"]["page_size"], 2,
            "the filter must not reset pagination"
        );
        assert_eq!(body["pagination"]["total_items"], 3);

        // A filter that matches nothing still answers with a well-formed
        // envelope rather than an empty body.
        let response = request
            .get("/api/posts?status=published")
            .add_header(auth_key, auth_value)
            .await;

        let body: serde_json::Value = response.json();
        assert_eq!(
            body["results"]
                .as_array()
                .expect("results is an array")
                .len(),
            0
        );
        assert_eq!(body["pagination"]["total_items"], 0);
    })
    .await;
}

/// The handlers take a `CurrentUser` extractor, so an anonymous
/// caller gets nothing. Worth pinning next to the tests that do send a token:
/// they would all still pass if the extractor were dropped.
#[tokio::test]
async fn list_rejects_an_anonymous_caller() {
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let response = request.get("/api/posts").await;
        assert_eq!(response.status_code(), 401);
    })
    .await;
}

/// A missing row is the framework's 404, after authentication: an anonymous
/// caller cannot tell which ids exist.
#[tokio::test]
async fn a_missing_post_answers_404() {
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        assert_eq!(request.get("/api/posts/9999").await.status_code(), 401);

        let user = prepare_data::init_user_login(request).await;
        let (auth_key, auth_value) = prepare_data::auth_header(&user.token);
        let response = request
            .get("/api/posts/9999")
            .add_header(auth_key, auth_value)
            .await;
        assert_eq!(response.status_code(), 404);
        assert_eq!(response.json::<serde_json::Value>()["error"], "not_found");
    })
    .await;
}
