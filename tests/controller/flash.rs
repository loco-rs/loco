//! Flash messages, form errors and old input through a router: a flash set
//! before a redirect is shown by the first HTML page and only that one, and
//! survives redirects and non-HTML requests in between.

use std::collections::{BTreeMap, HashMap};

use axum::http::StatusCode;
use loco_rs::{
    auth::session::{Flash, Session},
    config::{Auth, SessionConfig, SessionStoreKind},
    controller::AppRoutes,
    prelude::*,
    tests_cfg::db::AppHook,
    validation::{ModelValidationErrors, ValidationError},
    TestServer,
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
struct PostParams {
    title: String,
    #[serde(default)]
    password: String,
}

/// What a view would render: every message, the title field with its old
/// value and errors, and the password field, which must come back empty.
async fn page() -> Result<Response> {
    let html = loco_rs::controller::views::template(
        r#"<main>{% for kind, msg in flash() %}<p class="{{ kind }}">{{ msg }}</p>{% endfor %}<input name="title" value="{{ old(name="title") }}">{% for e in field_errors(name="title") %}<i>{{ e }}</i>{% endfor %}[{{ old(name="password") }}]</main>"#,
        serde_json::json!({}),
    )?;
    format::html(&html)
}

async fn notice(session: Session) -> Result<Response> {
    let session = session.flash("notice", "Post created")?;
    Ok((session, format::redirect("/page")?).into_response())
}

async fn hop() -> Result<Response> {
    format::redirect("/hop2")
}

async fn hop2() -> Result<Response> {
    format::redirect("/page")
}

async fn api() -> Result<Response> {
    format::json(serde_json::json!({ "ok": true }))
}

async fn create(session: Session, Form(params): Form<PostParams>) -> Result<Response> {
    if params.title.len() >= 3 {
        return Ok((
            session.flash("notice", "Saved")?,
            format::redirect("/page")?,
        )
            .into_response());
    }
    let errors = ModelValidationErrors {
        errors: BTreeMap::from([(
            "title".to_string(),
            vec![ValidationError {
                code: "length".to_string(),
                message: Some("is too short".to_string()),
                params: HashMap::new(),
            }],
        )]),
    };
    let session = session.flash_errors(&errors)?.flash_input(&params)?;
    Ok((session, format::redirect("/page")?).into_response())
}

async fn extracted(flash: Flash) -> Result<Response> {
    format::text(flash.get("notice").unwrap_or("none"))
}

async fn login(session: Session) -> Result<Response> {
    Ok((session.renew().set_user_id("alice"), format::text("in")?).into_response())
}

async fn app(configure: impl FnOnce(&mut SessionConfig)) -> TestServer {
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    let mut session = SessionConfig {
        secret: Some("an-integration-test-secret-that-is-long-enough".to_string()),
        ..Default::default()
    };
    configure(&mut session);
    ctx.config.auth = Some(Auth {
        session: Some(session),
        ..Default::default()
    });
    let router = AppRoutes::empty()
        .add_route(
            Routes::new()
                .add("/page", get(page))
                .add("/notice", get(notice))
                .add("/hop", get(hop))
                .add("/hop2", get(hop2))
                .add("/api", get(api))
                .add("/posts", post(create))
                .add("/extracted", get(extracted))
                .add("/login", get(login)),
        )
        .to_router::<AppHook>(ctx.clone(), axum::Router::new())
        .unwrap();
    TestServer::builder().save_cookies().build(router).unwrap()
}

fn set_cookies(headers: &axum::http::HeaderMap) -> Vec<String> {
    headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn a_flash_is_shown_once_and_the_page_removes_it() {
    let server = app(|_| {}).await;

    let set = server.get("/notice").await;
    assert_eq!(set.status_code(), StatusCode::SEE_OTHER);
    assert!(set_cookies(set.headers())
        .iter()
        .any(|c| c.starts_with("loco_session_flash=") && !c.starts_with("loco_session_flash=;")));

    let shown = server.get("/page").await;
    assert!(shown
        .text()
        .contains(r#"<p class="notice">Post created</p>"#));
    assert!(
        set_cookies(shown.headers())
            .iter()
            .any(|c| c.starts_with("loco_session_flash=;")),
        "the page that showed it removes it"
    );

    let again = server.get("/page").await;
    assert!(!again.text().contains("Post created"));
}

#[tokio::test]
async fn a_flash_survives_redirects_and_non_html_requests() {
    let server = app(|_| {}).await;
    server.get("/notice").await;

    let hop = server.get("/hop").await;
    assert_eq!(hop.status_code(), StatusCode::SEE_OTHER);
    assert!(
        set_cookies(hop.headers()).is_empty(),
        "a redirect does not consume it"
    );
    server.get("/hop2").await;
    let api = server.get("/api").await;
    assert_eq!(api.status_code(), StatusCode::OK);
    assert!(
        set_cookies(api.headers()).is_empty(),
        "JSON does not consume it"
    );

    assert!(server.get("/page").await.text().contains("Post created"));
    assert!(!server.get("/page").await.text().contains("Post created"));
}

#[tokio::test]
async fn errors_and_old_input_come_back_without_the_password() {
    let server = app(|_| {}).await;

    let res = server
        .post("/posts")
        .form(&PostParams {
            title: "ab".to_string(),
            password: "hunter2".to_string(),
        })
        .await;
    assert_eq!(res.status_code(), StatusCode::SEE_OTHER);
    assert!(
        !set_cookies(res.headers()).concat().contains("hunter2"),
        "the secret is not in the cookie"
    );

    let html = server.get("/page").await.text();
    assert!(html.contains(r#"value="ab""#), "{html}");
    assert!(html.contains("<i>is too short</i>"), "{html}");
    assert!(html.contains("[]"), "password is not echoed: {html}");
    assert!(!html.contains("hunter2"));

    let again = server.get("/page").await.text();
    assert!(!again.contains("is too short"));
}

#[tokio::test]
async fn a_successful_post_flashes_a_notice() {
    let server = app(|_| {}).await;
    server
        .post("/posts")
        .form(&PostParams {
            title: "long enough".to_string(),
            password: String::new(),
        })
        .await;
    assert!(server.get("/page").await.text().contains(">Saved<"));
}

#[tokio::test]
async fn the_extractor_sees_the_flash() {
    let server = app(|_| {}).await;
    server.get("/extracted").await.assert_text("none");
    server.get("/notice").await;
    server.get("/extracted").await.assert_text("Post created");
}

#[tokio::test]
async fn a_flash_only_response_does_not_rewrite_a_server_side_session() {
    let server = app(|s| s.store = SessionStoreKind::Database).await;
    server.get("/login").await;

    let res = server.get("/notice").await;
    let names: Vec<String> = set_cookies(res.headers())
        .iter()
        .filter_map(|c| c.split('=').next().map(str::to_string))
        .collect();
    assert_eq!(
        names,
        ["loco_session_flash"],
        "the session cookie is untouched"
    );

    assert!(server.get("/page").await.text().contains("Post created"));
}
