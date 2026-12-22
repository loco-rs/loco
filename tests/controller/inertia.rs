//! The Inertia protocol through the default middleware stack, with requests
//! that carry what the client (`@inertiajs/core` 3) sends.

use axum::http::{header, HeaderName, StatusCode};
use loco_rs::{
    auth::session::Session,
    config::{Auth, SessionConfig},
    controller::{
        inertia::{
            X_INERTIA, X_INERTIA_ERROR_BAG, X_INERTIA_LOCATION, X_INERTIA_PARTIAL_COMPONENT,
            X_INERTIA_PARTIAL_DATA, X_INERTIA_VERSION,
        },
        middleware::forgery_protection::{ForgeryProtection, Mode},
    },
    prelude::*,
    tests_cfg::db::AppHook,
    TestServer,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const VERSION: &str = "v1";

#[derive(Deserialize, Serialize, Validate)]
struct PostParams {
    #[validate(length(min = 3, message = "is too short"))]
    #[validate(contains(pattern = "!", message = "is not exciting"))]
    title: String,
    #[serde(default)]
    body: String,
}

async fn new(inertia: Inertia) -> Result<Response> {
    inertia.render("Posts/New", json!({ "drafts": 2 }))
}

async fn create(
    inertia: Inertia,
    session: Session,
    form: Result<Valid<Json<PostParams>>, Invalid>,
) -> Result<Response> {
    let back = inertia.redirect("/posts/new")?;
    let session = match form {
        Ok(Valid(Json(params))) => session.flash("notice", format!("Saved {}", params.title))?,
        Err(invalid) => invalid.flash_errors(session)?,
    };
    Ok((session, back).into_response())
}

async fn update(inertia: Inertia) -> Result<Response> {
    inertia.redirect("/posts/new")
}

async fn away(inertia: Inertia) -> Result<Response> {
    inertia.location("https://example.com/pay")
}

async fn server(forgery_protection: Option<Mode>) -> TestServer {
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    ctx.config.auth = Some(Auth {
        session: Some(SessionConfig {
            secret: Some("an-integration-test-secret-that-is-long-enough".into()),
            ..Default::default()
        }),
        ..Default::default()
    });
    ctx.config.server.middlewares.forgery_protection =
        forgery_protection.map(|mode| ForgeryProtection {
            enable: true,
            mode,
            ..Default::default()
        });
    ctx.shared_store.insert(InertiaConfig::new(VERSION));

    let mut routes = RouteSet::new();
    routes.get("/posts/new", new);
    routes.post("/posts", create);
    routes.put("/posts/1", update);
    routes.patch("/posts/1", update);
    routes.delete("/posts/1", update);
    routes.get("/away", away);
    let router = loco_rs::boot::build_router::<AppHook>(routes, ctx, axum::Router::new()).unwrap();
    TestServer::builder().save_cookies().build(router).unwrap()
}

fn name(name: &'static str) -> HeaderName {
    HeaderName::from_static(name)
}

/// `request` as the client sends it.
fn inertia(request: axum_test::TestRequest) -> axum_test::TestRequest {
    inertia_at(VERSION, request)
}

/// `request` from a client whose page has the assets of `version`.
fn inertia_at(version: &'static str, request: axum_test::TestRequest) -> axum_test::TestRequest {
    request
        .add_header(header::ACCEPT, "text/html, application/xhtml+xml")
        .add_header(name("x-requested-with"), "XMLHttpRequest")
        .add_header(name(X_INERTIA), "true")
        .add_header(name(X_INERTIA_VERSION), version)
        .add_header(name("sec-fetch-site"), "same-origin")
}

async fn page(server: &TestServer) -> Value {
    let res = inertia(server.get("/posts/new")).await;
    res.assert_status_ok();
    res.json()
}

#[tokio::test]
async fn the_first_visit_is_html_with_the_page_object() {
    let res = server(None).await.get("/posts/new").await;
    res.assert_status_ok();
    assert_eq!(res.header(header::CONTENT_TYPE), "text/html; charset=utf-8");
    let html = res.text();
    let (_, rest) = html
        .split_once(r#"<script data-page="app" type="application/json">"#)
        .unwrap();
    let (data, rest) = rest.split_once("</script>").unwrap();
    assert!(rest.starts_with(r#"<div id="app"></div>"#));
    assert_eq!(
        serde_json::from_str::<Value>(data).unwrap(),
        json!({
            "component": "Posts/New",
            "props": { "errors": {}, "drafts": 2 },
            "url": "/posts/new",
            "version": VERSION,
        })
    );
}

#[tokio::test]
async fn an_inertia_visit_is_json_with_the_inertia_and_vary_headers() {
    let server = server(None).await;
    let res = inertia(server.get("/posts/new")).await;
    res.assert_status_ok();
    assert_eq!(res.header(name(X_INERTIA)), "true");
    assert_eq!(res.header(header::CONTENT_TYPE), "application/json");
    let vary: Vec<_> = res
        .iter_headers_by_name(header::VARY)
        .map(|v| v.to_str().unwrap().to_lowercase())
        .collect();
    assert!(vary.iter().any(|v| v.contains(X_INERTIA)), "{vary:?}");
    assert_eq!(res.json::<Value>()["component"], "Posts/New");
}

#[tokio::test]
async fn an_old_version_is_a_409_and_the_flash_waits_for_the_reload() {
    let server = server(None).await;
    inertia(server.post("/posts"))
        .json(&json!({ "title": "Hi!" }))
        .await
        .assert_status(StatusCode::FOUND);

    let res = inertia_at("v0", server.get("/posts/new?tab=a")).await;
    res.assert_status(StatusCode::CONFLICT);
    assert_eq!(res.header(name(X_INERTIA_LOCATION)), "/posts/new?tab=a");
    assert!(res.maybe_header(name(X_INERTIA)).is_none());

    // The client now loads the address as a browser does.
    let html = server.get("/posts/new?tab=a").await.text();
    assert!(html.contains(r#""flash":{"notice":"Saved Hi!"}"#), "{html}");
}

#[tokio::test]
async fn a_redirect_after_put_patch_or_delete_is_a_303() {
    let server = server(None).await;
    for request in [
        server.put("/posts/1"),
        server.patch("/posts/1"),
        server.delete("/posts/1"),
    ] {
        let res = inertia(request).await;
        res.assert_status(StatusCode::SEE_OTHER);
        assert_eq!(res.header(header::LOCATION), "/posts/new");
    }
}

#[tokio::test]
async fn a_partial_reload_has_the_props_asked_for_and_the_errors() {
    let server = server(None).await;
    let partial = |only: &'static str| {
        inertia(server.get("/posts/new"))
            .add_header(name(X_INERTIA_PARTIAL_COMPONENT), "Posts/New")
            .add_header(name(X_INERTIA_PARTIAL_DATA), only)
    };
    let page: Value = partial("drafts").await.json();
    assert_eq!(page["props"], json!({ "errors": {}, "drafts": 2 }));
    let page: Value = partial("other").await.json();
    assert_eq!(page["props"], json!({ "errors": {} }));
}

#[tokio::test]
async fn validation_errors_are_in_the_errors_prop_after_the_redirect_once() {
    let server = server(None).await;
    // A body no cookie could hold: only the errors are flashed.
    let res = inertia(server.post("/posts"))
        .json(&json!({ "title": "x", "body": "long ".repeat(2000) }))
        .await;
    res.assert_status(StatusCode::FOUND);
    assert_eq!(res.header(header::LOCATION), "/posts/new");

    let shown = page(&server).await;
    let title = &shown["props"]["errors"]["title"];
    assert!(
        title == "is too short" || title == "is not exciting",
        "one message as text: {title}"
    );
    assert_eq!(page(&server).await["props"]["errors"], json!({}));
}

#[tokio::test]
async fn validation_errors_go_under_the_error_bag_of_the_visit() {
    let server = server(None).await;
    // The client sends the header with the form and, as part of the same
    // request, with the redirect it follows.
    let bag = |req: axum_test::TestRequest| {
        inertia(req).add_header(name(X_INERTIA_ERROR_BAG), "createPost")
    };
    assert_eq!(
        bag(server.get("/posts/new")).await.json::<Value>()["props"]["errors"],
        json!({})
    );
    bag(server.post("/posts"))
        .json(&json!({ "title": "x!" }))
        .await;
    let page: Value = bag(server.get("/posts/new")).await.json();
    assert_eq!(
        page["props"]["errors"],
        json!({ "createPost": { "title": "is too short" } })
    );
}

#[tokio::test]
async fn an_outside_address_is_a_409_for_the_client() {
    let server = server(None).await;
    let res = inertia(server.get("/away")).await;
    res.assert_status(StatusCode::CONFLICT);
    assert_eq!(
        res.header(name(X_INERTIA_LOCATION)),
        "https://example.com/pay"
    );
    let res = server.get("/away").await;
    res.assert_status(StatusCode::FOUND);
    assert_eq!(res.header(header::LOCATION), "https://example.com/pay");
}

#[tokio::test]
async fn header_mode_forgery_protection_takes_the_client_as_it_is() {
    let server = server(Some(Mode::Header)).await;
    inertia(server.post("/posts"))
        .json(&json!({ "title": "Hi!" }))
        .await
        .assert_status(StatusCode::FOUND);
    server
        .post("/posts")
        .add_header(name("sec-fetch-site"), "cross-site")
        .json(&json!({ "title": "Hi!" }))
        .await
        .assert_status(StatusCode::FORBIDDEN);
    assert!(server
        .get("/posts/new")
        .await
        .maybe_cookie("XSRF-TOKEN")
        .is_none());
}

#[tokio::test]
async fn token_mode_forgery_protection_takes_the_token_from_the_cookie() {
    let server = server(Some(Mode::Token)).await;
    let first = server.get("/posts/new").await;
    let cookie = first.cookie("XSRF-TOKEN");
    // The client reads it with a script.
    assert_ne!(cookie.http_only(), Some(true));
    assert_eq!(cookie.path(), Some("/"));

    let post = || inertia(server.post("/posts")).json(&json!({ "title": "Hi!" }));
    post().await.assert_status(StatusCode::FORBIDDEN);
    post()
        .add_header(name("x-xsrf-token"), "forged")
        .await
        .assert_status(StatusCode::FORBIDDEN);
    post()
        .add_header(name("x-xsrf-token"), cookie.value())
        .await
        .assert_status(StatusCode::FOUND);
}
