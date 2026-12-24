//! What a request can ask for: the size of a page.
use axum::{body::Body, http::Request};
use loco_rs::{boot, controller::RouteSet, prelude::*, tests_cfg};
use serde::Deserialize;
use tower::ServiceExt;

async fn plain(Query(p): Query<PaginationQuery>) -> Result<Response> {
    format::text(&format!("{} {}", p.page, p.page_size))
}

#[derive(Deserialize)]
struct Search {
    title: Option<String>,
    #[serde(flatten)]
    pagination: PaginationQuery,
}

async fn flattened(Query(search): Query<Search>) -> Result<Response> {
    let p = search.pagination;
    format::text(&format!("{:?} {} {}", search.title, p.page, p.page_size))
}

async fn up_to_1000(Query(p): Query<PaginationUpTo<1000>>) -> Result<Response> {
    format::text(&format!("{} {}", p.page, p.page_size))
}

async fn app(max_page_size: Option<u64>) -> axum::Router {
    let mut ctx = tests_cfg::app::get_app_context().await;
    if let Some(max) = max_page_size {
        ctx.config.server.max_page_size = max;
    }
    let mut routes = RouteSet::new();
    routes.get("/plain", plain);
    routes.get("/flattened", flattened);
    routes.get("/export", up_to_1000);
    boot::build_router::<tests_cfg::db::AppHook>(routes, ctx, axum::Router::new()).unwrap()
}

async fn get(app: &axum::Router, uri: &str) -> String {
    let request = Request::get(uri).body(Body::empty()).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    let body = axum::body::to_bytes(response.into_body(), 1000)
        .await
        .unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

#[tokio::test]
async fn a_request_cannot_ask_for_a_page_of_any_size() {
    let app = app(None).await;
    assert_eq!(get(&app, "/plain").await, "1 25");
    assert_eq!(get(&app, "/plain?page_size=100").await, "1 100");
    assert_eq!(
        get(&app, "/plain?page=2&page_size=100000000").await,
        "2 100"
    );
    assert_eq!(
        get(&app, "/flattened?title=a&page_size=100000000").await,
        "Some(\"a\") 1 100"
    );
}

#[tokio::test]
async fn the_largest_page_is_a_setting() {
    let small = app(Some(10)).await;
    assert_eq!(get(&small, "/plain?page_size=100").await, "1 10");
    assert_eq!(get(&small, "/flattened?page_size=100").await, "None 1 10");
    let unlimited = app(Some(0)).await;
    assert_eq!(
        get(&unlimited, "/plain?page_size=100000000").await,
        "1 100000000"
    );
}

#[tokio::test]
async fn an_endpoint_can_have_its_own_largest_page() {
    let app = app(None).await;
    assert_eq!(get(&app, "/export").await, "1 25");
    assert_eq!(get(&app, "/export?page_size=500").await, "1 500");
    assert_eq!(get(&app, "/export?page=3&page_size=5000").await, "3 1000");
}

async fn upload(mut form: Multipart) -> Result<Response> {
    let mut files = 0;
    while let Some(field) = form.next_field().await? {
        if field.name() == Some("file") {
            loco_rs::attachments::Upload::from_field(field).await?;
            files += 1;
        }
    }
    format::text(&files.to_string())
}

/// One field of `size` bytes, posted to an app that takes 2 MB.
async fn post_multipart(name: &str, size: usize) -> u16 {
    let ctx = tests_cfg::app::get_app_context().await;
    let mut routes = RouteSet::new();
    routes.post("/upload", upload);
    let app = boot::build_router::<tests_cfg::db::AppHook>(routes, ctx, axum::Router::new());
    let body = format!(
        "--b\r\ncontent-disposition: form-data; name=\"{name}\"; filename=\"a\"\r\n\r\n{}\r\n--b--\r\n",
        "x".repeat(size)
    );
    let request = Request::post("/upload")
        .header("content-type", "multipart/form-data; boundary=b")
        .body(Body::from(body))
        .unwrap();
    app.unwrap()
        .oneshot(request)
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn a_multipart_form_over_the_limit_is_too_large() {
    assert_eq!(post_multipart("file", 1000).await, 200);
    // The field is read, and the field is skipped.
    assert_eq!(post_multipart("file", 3_000_000).await, 413);
    assert_eq!(post_multipart("other", 3_000_000).await, 413);
}
