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

async fn logout(session: Session) -> Result<Response> {
    Ok((session.clear(), format::redirect("/page")?).into_response())
}

/// Shows the held flash and flashes something new in the same response.
async fn page_and_flash(session: Session) -> Result<Response> {
    let session = session.flash("alert", "Fresh news")?;
    Ok((session, page().await?).into_response())
}

async fn app(configure: impl FnOnce(&mut SessionConfig)) -> TestServer {
    app_with_ctx(configure).await.0
}

async fn app_with_ctx(configure: impl FnOnce(&mut SessionConfig)) -> (TestServer, AppContext) {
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
                .add("/login", get(login))
                .add("/logout", get(logout))
                .add("/page_and_flash", get(page_and_flash)),
        )
        .to_router::<AppHook>(ctx.clone(), axum::Router::new())
        .unwrap();
    let server = TestServer::builder().save_cookies().build(router).unwrap();
    (server, ctx)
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

async fn scalar(ctx: &AppContext, sql: &str) -> i64 {
    use sea_orm::{ConnectionTrait, Statement};

    let row = ctx
        .db
        .query_one_raw(Statement::from_string(
            ctx.db.get_database_backend(),
            sql.to_string(),
        ))
        .await
        .unwrap()
        .unwrap();
    row.try_get_by_index(0).unwrap()
}

#[tokio::test]
async fn a_flash_only_response_does_not_rewrite_a_server_side_session() {
    let (server, ctx) = app_with_ctx(|s| s.store = SessionStoreKind::Database).await;
    ctx.clock.freeze();
    server.get("/login").await;
    let expires_at = scalar(&ctx, "SELECT expires_at FROM loco_sessions").await;
    // A rewrite now would move the expiry by as much.
    ctx.clock.travel(chrono::Duration::seconds(10));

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
    assert_eq!(
        scalar(&ctx, "SELECT expires_at FROM loco_sessions").await,
        expires_at,
        "the stored session is not rewritten"
    );

    assert!(server.get("/page").await.text().contains("Post created"));
    assert_eq!(
        scalar(&ctx, "SELECT expires_at FROM loco_sessions").await,
        expires_at,
        "nor is it when the page consumes the flash"
    );
}

#[tokio::test]
async fn head_and_prefetch_requests_do_not_consume_the_flash() {
    let server = app(|_| {}).await;
    server.get("/notice").await;

    let head = server.method(axum::http::Method::HEAD, "/page").await;
    assert!(set_cookies(head.headers()).is_empty(), "HEAD keeps it");
    for (name, value) in [
        ("Sec-Purpose", "prefetch"),
        ("Purpose", "prefetch"),
        ("X-Sec-Purpose", "prefetch"),
    ] {
        let prefetch = server.get("/page").add_header(name, value).await;
        assert!(
            set_cookies(prefetch.headers()).is_empty(),
            "{name}: {value} keeps it"
        );
    }

    assert!(server.get("/page").await.text().contains("Post created"));
    assert!(!server.get("/page").await.text().contains("Post created"));
}

#[tokio::test]
async fn a_page_that_shows_a_flash_and_flashes_again_shows_each_once() {
    let server = app(|_| {}).await;
    server.get("/notice").await;

    let shown = server.get("/page_and_flash").await.text();
    assert!(shown.contains("Post created"), "{shown}");

    let next = server.get("/page").await.text();
    assert!(next.contains("Fresh news"), "{next}");
    assert!(!next.contains("Post created"), "shown once: {next}");

    assert!(!server.get("/page").await.text().contains("Fresh news"));
}

#[tokio::test]
async fn signing_out_drops_a_flash_not_yet_shown() {
    let server = app(|_| {}).await;
    server
        .post("/posts")
        .form(&PostParams {
            title: "ab".to_string(),
            password: String::new(),
        })
        .await;

    let out = server.get("/logout").await;
    assert!(set_cookies(out.headers())
        .iter()
        .any(|c| c.starts_with("loco_session_flash=;")));
    let html = server.get("/page").await.text();
    assert!(!html.contains("is too short"), "{html}");
    assert!(!html.contains(r#"value="ab""#), "{html}");
}

#[tokio::test]
async fn nested_secrets_never_reach_the_flash() {
    #[derive(Serialize)]
    struct Card {
        holder: String,
        cvc: String,
    }
    #[derive(Serialize)]
    struct Signup {
        title: String,
        api_token: String,
        card: Card,
    }

    #[allow(clippy::items_after_statements)]
    async fn signup(session: Session) -> Result<Response> {
        let session = session.flash_input(&Signup {
            title: "ab".to_string(),
            api_token: "tok-123".to_string(),
            card: Card {
                holder: "Ann".to_string(),
                cvc: "987".to_string(),
            },
        })?;
        Ok((session, format::redirect("/extracted")?).into_response())
    }
    #[allow(clippy::items_after_statements)]
    async fn show(flash: Flash) -> Result<Response> {
        format::json(serde_json::json!({
            "title": flash.old("title"),
            "api_token": flash.old("api_token"),
            "card": flash.old("card"),
        }))
    }

    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    ctx.config.auth = Some(Auth {
        session: Some(SessionConfig {
            secret: Some("an-integration-test-secret-that-is-long-enough".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    });
    let router = AppRoutes::empty()
        .add_route(
            Routes::new()
                .add("/signup", get(signup))
                .add("/extracted", get(show)),
        )
        .to_router::<AppHook>(ctx, axum::Router::new())
        .unwrap();
    let server = TestServer::builder().save_cookies().build(router).unwrap();

    let res = server.get("/signup").await;
    assert!(!set_cookies(res.headers()).concat().contains("tok-123"));
    let shown: serde_json::Value = server.get("/extracted").await.json();
    assert_eq!(
        shown,
        serde_json::json!({
            "title": "ab",
            "api_token": null,
            "card": { "holder": "Ann" },
        })
    );
}

// ---- the redis store --------------------------------------------------------

#[cfg(feature = "cache_redis")]
mod on_redis {
    use testcontainers::{
        core::{ContainerPort, WaitFor},
        runners::AsyncRunner,
        GenericImage,
    };

    use super::*;

    #[tokio::test]
    async fn a_flash_works_the_same_on_the_redis_store() {
        let container = GenericImage::new("redis", "7-alpine")
            .with_exposed_port(ContainerPort::Tcp(6379))
            .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
            .start()
            .await
            .expect("start redis");
        let port = container
            .get_host_port_ipv4(6379)
            .await
            .expect("redis port");
        let url = format!("redis://127.0.0.1:{port}");
        let server = app(move |s| {
            s.store = SessionStoreKind::Redis;
            s.redis_uri = Some(url);
        })
        .await;
        server.get("/login").await.assert_text("in");

        let res = server.get("/notice").await;
        let names: Vec<String> = set_cookies(res.headers())
            .iter()
            .filter_map(|c| c.split('=').next().map(str::to_string))
            .collect();
        assert_eq!(names, ["loco_session_flash"]);

        assert!(server.get("/page").await.text().contains("Post created"));
        assert!(!server.get("/page").await.text().contains("Post created"));
    }
}
