//! End-to-end OAuth sign-in against an in-process fake provider.
//!
//! The fake runs on a random port and behaves like GitHub: `/authorize`
//! issues a code bound to the PKCE challenge and redirect URI, `/token`
//! insists on both, and `/user` + `/user/emails` answer only to the token.
//! The test plays the browser between the Loco app (an `axum-test` server
//! that keeps cookies) and the fake.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Mutex, Once},
};

use axum::{
    extract::{Form, Query, State},
    http::{header, request::Parts, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use loco_rs::{
    auth::{
        cookies::{self, CookieOptions, EncryptedCookies, SignedCookies},
        oauth::{self, state::FlowState, Identity, OAuthFailure, OAuthHandler, SignIn},
    },
    config::{Auth, OAuthConfig, OAuthProviderConfig, SessionConfig, SessionStoreKind},
    prelude::*,
    tests_cfg::db::AppHook,
    TestServer,
};
use serde_json::json;
use sha2::{Digest, Sha256};

const CLIENT_ID: &str = "fake-client";
const CLIENT_SECRET: &str = "fake-secret";
const TOKEN: &str = "gho_fake_access_token";
const SECRET: &str = "an-integration-test-secret-that-is-long-enough";

#[derive(Default)]
struct Fake {
    /// code -> (code_challenge, redirect_uri)
    codes: HashMap<String, (Option<String>, String)>,
    /// Form fields of every token request.
    token_requests: Vec<HashMap<String, String>>,
    login: String,
}

type Shared = Arc<Mutex<Fake>>;

async fn authorize(
    State(fake): State<Shared>,
    Query(q): Query<HashMap<String, String>>,
) -> Redirect {
    let code = format!("code-{}", fake.lock().unwrap().codes.len());
    fake.lock().unwrap().codes.insert(
        code.clone(),
        (q.get("code_challenge").cloned(), q["redirect_uri"].clone()),
    );
    Redirect::to(&format!(
        "{}?code={code}&state={}",
        q["redirect_uri"], q["state"]
    ))
}

async fn token(
    State(fake): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let mut fake = fake.lock().unwrap();
    fake.token_requests.push(form.clone());
    let error = |code: &str| Json(json!({ "error": code, "error_description": "nope" }));
    if form.get("client_id").map(String::as_str) != Some(CLIENT_ID)
        || form.get("client_secret").map(String::as_str) != Some(CLIENT_SECRET)
    {
        return error("invalid_client");
    }
    let Some((challenge, redirect_uri)) = form.get("code").and_then(|c| fake.codes.remove(c))
    else {
        // GitHub-style: a bad code is an error body with a 200.
        return error("bad_verification_code");
    };
    if form.get("redirect_uri") != Some(&redirect_uri) {
        return error("redirect_uri_mismatch");
    }
    let verified = form
        .get("code_verifier")
        .map(|v| URL_SAFE_NO_PAD.encode(Sha256::digest(v.as_bytes())));
    if verified != challenge {
        return error("invalid_grant");
    }
    Json(json!({ "access_token": TOKEN, "token_type": "bearer", "scope": "read:user,user:email" }))
}

fn authorized(headers: &HeaderMap) -> bool {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        == Some(&format!("Bearer {TOKEN}"))
}

async fn user(State(fake): State<Shared>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let login = fake.lock().unwrap().login.clone();
    Json(
        json!({ "id": 583_231, "login": login, "name": "The Octocat", "email": null,
                 "avatar_url": "https://avatars.example/u/583231" }),
    )
    .into_response()
}

async fn emails(headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!([
        { "email": "secondary@example.com", "primary": false, "verified": true },
        { "email": "octocat@example.com", "primary": true, "verified": true }
    ]))
    .into_response()
}

async fn start_fake() -> (String, Shared) {
    let fake: Shared = Arc::new(Mutex::new(Fake {
        login: "octocat".to_string(),
        ..Default::default()
    }));
    let app = Router::new()
        .route("/login/oauth/authorize", get(authorize))
        .route("/login/oauth/access_token", post(token))
        .route("/api/v3/user", get(user))
        .route("/api/v3/user/emails", get(emails))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, fake)
}

struct Handler;

#[async_trait]
impl OAuthHandler for Handler {
    async fn on_sign_in(_ctx: &AppContext, identity: &Identity) -> Result<SignIn> {
        if identity.login.as_deref() == Some("blocked") {
            return Err(Error::Unauthorized("not on the allowlist".to_string()));
        }
        if identity.login.as_deref() == Some("broken") {
            return Err(Error::string("the database is down"));
        }
        // The session id carries what the test wants to assert on.
        let sign_in = SignIn::new(format!(
            "{}:{}:{}",
            identity.provider,
            identity.uid,
            identity.email.as_deref().unwrap_or("-")
        ));
        // `plain` leaves the landing page to the framework.
        if identity.login.as_deref() == Some("plain") {
            return Ok(sign_in);
        }
        Ok(sign_in.redirect_to("/welcome"))
    }

    async fn on_failure(
        ctx: &AppContext,
        parts: &Parts,
        failure: &OAuthFailure,
    ) -> Result<Response> {
        // The callback request is at hand: answer API clients in JSON.
        if parts
            .headers
            .get(header::ACCEPT)
            .is_some_and(|v| v.as_bytes() == b"application/json")
        {
            return format::json(json!({ "error": failure.kind.as_str() }));
        }
        oauth::default_failure(ctx, failure)
    }
}

async fn me(CurrentUser(id): CurrentUser<String>) -> Result<Response> {
    format::text(&id)
}

async fn maybe(MaybeCurrentUser(id): MaybeCurrentUser<String>) -> Result<Response> {
    format::text(id.as_deref().unwrap_or("anonymous"))
}

/// An app route next to the mounted ones, like a GitHub App's install
/// callback.
async fn setup() -> Result<Response> {
    format::text("app setup route")
}

struct App {
    server: TestServer,
    fake: Shared,
    ctx: AppContext,
}

async fn app(configure: impl FnOnce(&mut OAuthConfig)) -> App {
    app_with(SessionStoreKind::Cookie, configure).await
}

async fn app_with(store: SessionStoreKind, configure: impl FnOnce(&mut OAuthConfig)) -> App {
    app_full(store, |_| {}, configure).await
}

async fn app_full(
    store: SessionStoreKind,
    configure_session: impl FnOnce(&mut SessionConfig),
    configure: impl FnOnce(&mut OAuthConfig),
) -> App {
    listen();
    let (fake_url, fake) = start_fake().await;
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    let mut oauth = OAuthConfig {
        base_url: Some("http://app.test".to_string()),
        ..Default::default()
    };
    oauth.providers.insert(
        "github".to_string(),
        OAuthProviderConfig {
            client_id: CLIENT_ID.to_string(),
            client_secret: CLIENT_SECRET.to_string(),
            // GitHub Enterprise shape: one base URL, API under /api/v3.
            base_url: Some(fake_url),
            ..Default::default()
        },
    );
    configure(&mut oauth);
    let mut session = SessionConfig {
        secret: Some(SECRET.to_string()),
        sign_in_path: Some("/login".to_string()),
        store,
        ..Default::default()
    };
    configure_session(&mut session);
    ctx.config.auth = Some(Auth {
        session: Some(session),
        oauth: Some(oauth),
        ..Default::default()
    });

    let mut routes = RouteSet::new();
    routes.get("/auth/github/setup", setup);
    routes.get("/me", me);
    routes.get("/maybe", maybe);
    oauth::routes::<Handler>(&mut routes);
    let router =
        loco_rs::boot::build_router::<AppHook>(routes, ctx.clone(), axum::Router::new()).unwrap();
    let server = TestServer::builder().save_cookies().build(router).unwrap();
    App { server, fake, ctx }
}

/// The `Location` of a response.
macro_rules! location {
    ($res:expr) => {
        $res.header(header::LOCATION).to_str().unwrap().to_string()
    };
}

/// Follows the provider's authorize redirect the way a browser would, and
/// returns the app-relative callback path it lands on.
async fn visit_provider(authorize_url: &str) -> String {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let res = client.get(authorize_url).send().await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let callback = res.headers()[header::LOCATION].to_str().unwrap();
    callback
        .strip_prefix("http://app.test")
        .expect("the provider redirects to the configured base_url")
        .to_string()
}

#[tokio::test]
async fn signs_in_end_to_end_and_out_again() {
    let App { server, fake, .. } = app(|_| {}).await;

    // Signed out: browsers are sent to sign in with a return_to.
    let res = server
        .get("/me?tab=1")
        .add_header(header::ACCEPT, "text/html")
        .await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(location!(res), "/login?return_to=/me%3Ftab%3D1");

    let res = server.get("/auth/github?return_to=/me").await;
    res.assert_status(StatusCode::SEE_OTHER);
    let authorize = location!(res);
    let set_cookie = res.header(header::SET_COOKIE).to_str().unwrap().to_string();
    assert!(
        set_cookie.starts_with("loco_oauth_state_github="),
        "{set_cookie}"
    );
    assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Max-Age=600"), "{set_cookie}");

    let url = url::Url::parse(&authorize).unwrap();
    let q: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(q["client_id"], CLIENT_ID);
    assert_eq!(q["redirect_uri"], "http://app.test/auth/github/callback");
    assert_eq!(q["scope"], "read:user user:email");
    assert_eq!(q["code_challenge_method"], "S256");

    let callback = visit_provider(&authorize).await;
    let res = server.get(&callback).await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(
        location!(res),
        "/me",
        "return_to wins over SignIn::redirect_to"
    );
    let cookies: Vec<_> = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert!(
        cookies
            .iter()
            .any(|c| c.starts_with("loco_oauth_state_github=;") && c.contains("Max-Age=0")),
        "the state cookie is cleared: {cookies:?}"
    );
    assert!(
        cookies.iter().any(|c| c.starts_with("loco_session=")),
        "{cookies:?}"
    );

    let token_request = fake.lock().unwrap().token_requests[0].clone();
    assert_eq!(token_request["grant_type"], "authorization_code");
    assert!(token_request.contains_key("code_verifier"));

    server
        .get("/me")
        .await
        .assert_text("github:583231:octocat@example.com");
    server
        .get("/maybe")
        .await
        .assert_text("github:583231:octocat@example.com");

    // Replaying the callback fails: the state was single-use.
    let replay = server.get(&callback).await;
    replay.assert_status(StatusCode::UNAUTHORIZED);
    assert!(replay.text().contains("expired"));

    let res = server.get("/auth/sign_out").await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(location!(res), "/");
    server.get("/me").await.assert_status_unauthorized();
    server.get("/maybe").await.assert_text("anonymous");
}

#[tokio::test]
async fn without_return_to_the_handler_picks_the_landing_page() {
    let App { server, .. } = app(|_| {}).await;
    let authorize = location!(server.get("/auth/github").await);
    let res = server.get(&visit_provider(&authorize).await).await;
    assert_eq!(location!(res), "/welcome");
}

#[tokio::test]
async fn an_off_site_return_to_is_ignored() {
    let App { server, .. } = app(|_| {}).await;
    for evil in [
        "//evil.example/x",
        "https://evil.example",
        "/\\evil.example",
    ] {
        let start = format!("/auth/github?return_to={}", urlencode(evil));
        let authorize = location!(server.get(&start).await);
        let res = server.get(&visit_provider(&authorize).await).await;
        assert_eq!(location!(res), "/welcome", "{evil}");
    }
}

fn urlencode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[tokio::test]
async fn a_forged_state_is_rejected_without_calling_the_provider() {
    let App { server, fake, .. } = app(|_| {}).await;
    let authorize = location!(server.get("/auth/github").await);
    let callback = visit_provider(&authorize).await;
    let url = url::Url::parse(&format!("http://app.test{callback}")).unwrap();
    let code = url
        .query_pairs()
        .find(|(k, _)| k == "code")
        .unwrap()
        .1
        .into_owned();

    let res = server
        .get(&format!("/auth/github/callback?code={code}&state=forged"))
        .await;
    res.assert_status(StatusCode::UNAUTHORIZED);
    assert!(fake.lock().unwrap().token_requests.is_empty());
    server.get("/me").await.assert_status_unauthorized();
}

#[tokio::test]
async fn a_callback_without_a_state_cookie_is_rejected() {
    let App { server, fake, .. } = app(|_| {}).await;
    let res = server
        .get("/auth/github/callback?code=code-0&state=anything")
        .await;
    res.assert_status(StatusCode::UNAUTHORIZED);
    assert!(res.text().contains("expired"));
    assert!(res.text().contains("href=\"/auth/github\""), "retry link");
    assert!(fake.lock().unwrap().token_requests.is_empty());
}

#[tokio::test]
async fn failures_redirect_to_failure_path_when_configured() {
    let App { server, .. } = app(|o| o.failure_path = Some("/login".to_string())).await;
    server.get("/auth/github").await;
    let res = server
        .get("/auth/github/callback?error=access_denied&error_description=%3Cscript%3E")
        .await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(location!(res), "/login?error=cancelled&provider=github");
}

#[tokio::test]
async fn a_refused_code_is_a_token_exchange_failure() {
    let App { server, .. } = app(|o| o.failure_path = Some("/login".to_string())).await;
    let authorize = location!(server.get("/auth/github").await);
    let callback = visit_provider(&authorize).await;
    let tampered = callback.replace("code=code-0", "code=wrong");
    let res = server.get(&tampered).await;
    assert_eq!(
        location!(res),
        "/login?error=token_exchange&provider=github"
    );
}

#[tokio::test]
async fn on_sign_in_can_deny() {
    let App { server, fake, .. } = app(|o| o.failure_path = Some("/login".to_string())).await;
    fake.lock().unwrap().login = "blocked".to_string();
    let authorize = location!(server.get("/auth/github").await);
    let res = server.get(&visit_provider(&authorize).await).await;
    assert_eq!(location!(res), "/login?error=denied&provider=github");
    server.get("/me").await.assert_status_unauthorized();
}

#[tokio::test]
async fn an_error_in_on_sign_in_spends_the_state_too() {
    let App { server, fake, .. } = app(|_| {}).await;
    fake.lock().unwrap().login = "broken".to_string();
    let authorize = location!(server.get("/auth/github").await);
    let res = server.get(&visit_provider(&authorize).await).await;
    res.assert_status_internal_server_error();
    let cleared = res.iter_headers_by_name("set-cookie").any(|cookie| {
        let cookie = cookie.to_str().unwrap();
        cookie.contains("oauth") && cookie.contains("Max-Age=0")
    });
    assert!(cleared, "{:?}", res.headers());
}

#[tokio::test]
async fn unknown_providers_are_not_found_and_app_routes_coexist() {
    let App { server, .. } = app(|_| {}).await;
    server.get("/auth/gitlab").await.assert_status_not_found();
    server
        .get("/auth/github/setup")
        .await
        .assert_text("app setup route");
}

thread_local! {
    /// What the app logged on the thread of this test.
    static LOGGED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct Logs;

impl std::io::Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        LOGGED.with_borrow_mut(|logged| logged.extend_from_slice(buf));
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Listens to the log for the whole program, before any app of this file runs. With a listener per
/// test, tracing can take a line that another thread logs first for one that nobody wants.
fn listen() {
    static LISTENING: Once = Once::new();
    LISTENING.call_once(|| {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(|| Logs)
            .init();
    });
}

/// Opens the sign-in route with `configure` applied to the provider, and
/// answers the response body and what was logged.
async fn start_unconfigured(configure: impl FnOnce(&mut OAuthProviderConfig)) -> (String, String) {
    let App { server, fake, .. } = app(|o| configure(o.providers.get_mut("github").unwrap())).await;
    LOGGED.with_borrow_mut(Vec::clear);
    let res = server.get("/auth/github").await;
    res.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert!(fake.lock().unwrap().codes.is_empty());
    let logged = String::from_utf8(LOGGED.take()).unwrap();
    (res.text(), logged)
}

#[tokio::test]
async fn a_missing_client_id_is_named_when_sign_in_starts() {
    let (body, logged) = start_unconfigured(|p| p.client_id = String::new()).await;
    assert!(
        logged.contains("auth.oauth.providers.github.client_id is empty"),
        "{logged}"
    );
    assert!(logged.contains("GITHUB_CLIENT_ID"), "{logged}");
    assert!(!logged.contains(CLIENT_SECRET), "{logged}");
    assert!(!body.contains(CLIENT_SECRET), "{body}");
}

#[tokio::test]
async fn a_missing_client_secret_is_named_when_sign_in_starts() {
    let (body, logged) = start_unconfigured(|p| p.client_secret = String::new()).await;
    assert!(
        logged.contains("auth.oauth.providers.github.client_secret is empty"),
        "{logged}"
    );
    assert!(logged.contains("GITHUB_CLIENT_SECRET"), "{logged}");
    assert!(!logged.contains(CLIENT_ID), "{logged}");
    assert!(!body.contains(CLIENT_ID), "{body}");
}

#[tokio::test]
async fn pkce_can_be_turned_off() {
    let App { server, fake, .. } = app(|o| {
        o.providers.get_mut("github").unwrap().pkce = Some(false);
    })
    .await;
    let authorize = location!(server.get("/auth/github").await);
    assert!(!authorize.contains("code_challenge"));
    let res = server.get(&visit_provider(&authorize).await).await;
    assert_eq!(location!(res), "/welcome");
    assert!(!fake.lock().unwrap().token_requests[0].contains_key("code_verifier"));
}

#[tokio::test]
async fn signs_in_and_out_on_the_database_store_with_remember_me() {
    let App { mut server, .. } = app_with(SessionStoreKind::Database, |_| {}).await;

    // `?remember=1` on the sign-in link carries through the provider.
    let authorize = location!(server.get("/auth/github?remember=1").await);
    let res = server.get(&visit_provider(&authorize).await).await;
    res.assert_status(StatusCode::SEE_OTHER);
    let session = res.cookie("loco_session");
    let remember = res.cookie("loco_remember");
    assert!(
        !session.value().contains("github"),
        "the cookie is an opaque id"
    );
    server
        .get("/me")
        .await
        .assert_text("github:583231:octocat@example.com");

    // Closing the browser keeps only the remember cookie.
    server.clear_cookies();
    server.add_cookie(remember);
    server
        .get("/me")
        .await
        .assert_text("github:583231:octocat@example.com");

    server.get("/auth/sign_out").await;
    server.get("/me").await.assert_status_unauthorized();

    // Without `remember` there is no remember cookie.
    server.clear_cookies();
    let authorize = location!(server.get("/auth/github").await);
    let res = server.get(&visit_provider(&authorize).await).await;
    assert!(res.maybe_cookie("loco_remember").is_none());
}

#[tokio::test]
async fn remember_on_the_cookie_store_is_ignored_not_a_500() {
    let App { server, .. } = app(|_| {}).await;
    let authorize = location!(server.get("/auth/github?remember=1").await);
    let res = server.get(&visit_provider(&authorize).await).await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert!(res.maybe_cookie("loco_remember").is_none());
    server
        .get("/me")
        .await
        .assert_text("github:583231:octocat@example.com");
}

/// The state cookie a `/auth/github` start set, decrypted.
fn flow_state(res: &loco_rs::TestResponse, name: &str) -> Option<FlowState> {
    let cookie = res.cookie(name);
    let mut headers = HeaderMap::new();
    headers.insert(
        header::COOKIE,
        HeaderValue::from_str(&format!("{}={}", cookie.name(), cookie.value())).unwrap(),
    );
    let options = CookieOptions {
        secure: false,
        max_age: None,
    };
    let key = cookies::derive_key(SECRET);
    assert!(
        SignedCookies::from_headers(&headers, key.clone(), options.clone())
            .get(name)
            .is_none(),
        "the state cookie is not merely signed"
    );
    EncryptedCookies::from_headers(&headers, key, options)
        .get(name)
        .and_then(|c| cookies::unseal::<FlowState>(c.value()))
}

#[tokio::test]
async fn the_state_cookie_is_encrypted_and_its_name_configurable() {
    let App { server, .. } = app(|o| o.state_cookie_name = Some("_app_oauth".to_string())).await;
    let res = server.get("/auth/github?return_to=/orgs/acme").await;
    let flow = flow_state(&res, "_app_oauth_github").expect("decrypts with the app key");
    assert_eq!(flow.return_to.as_deref(), Some("/orgs/acme"));
    assert!(res.maybe_cookie("loco_oauth_state_github").is_none());

    let res = server.get(&visit_provider(&location!(res)).await).await;
    assert_eq!(location!(res), "/orgs/acme");
    let cleared = res.cookie("_app_oauth_github");
    assert!(cleared.value().is_empty(), "the state cookie is cleared");
}

/// Starts a sign-in from `referer` (with `query`) and returns where it lands.
async fn land_from(server: &TestServer, query: &str, referer: &str) -> String {
    let res = server
        .get(&format!("/auth/github{query}"))
        .add_header(header::REFERER, referer)
        .await;
    let res = server.get(&visit_provider(&location!(res)).await).await;
    location!(res)
}

#[tokio::test]
async fn a_same_site_referer_is_the_last_resort_origin() {
    let App { server, fake, .. } = app(|_| {}).await;

    // `SignIn::redirect_to` wins over the Referer...
    let from = "http://app.test/orgs/acme?tab=2";
    assert_eq!(land_from(&server, "", from).await, "/welcome");
    // ...and an explicit return_to over both.
    assert_eq!(
        land_from(&server, "?return_to=/explicit", from).await,
        "/explicit"
    );

    // With neither redirect_to nor after_sign_in_path, the Referer is used.
    fake.lock().unwrap().login = "plain".to_string();
    assert_eq!(land_from(&server, "", from).await, "/orgs/acme?tab=2");
}

#[tokio::test]
async fn after_sign_in_path_wins_over_the_referer() {
    let App { server, fake, .. } =
        app(|o| o.after_sign_in_path = Some("/dashboard".to_string())).await;
    fake.lock().unwrap().login = "plain".to_string();
    let from = "http://app.test/orgs/acme";
    assert_eq!(land_from(&server, "", from).await, "/dashboard");
    assert_eq!(
        land_from(&server, "?return_to=/explicit", from).await,
        "/explicit"
    );
}

#[tokio::test]
async fn only_same_site_non_sign_in_referers_are_used() {
    let App { server, fake, .. } = app(|_| {}).await;
    fake.lock().unwrap().login = "plain".to_string();

    // Off-site, other-scheme, other-port and sign-in-page referers are
    // ignored.
    for referer in [
        "http://evil.example/orgs/acme",
        "http://app.test.evil.example/x",
        "https://app.test/orgs/acme",
        "http://app.test:8080/orgs/acme",
        "http://app.test/login?return_to=%2Fx",
        "http://app.test/login/",
        "http://app.test/auth/github",
        "javascript:alert(1)",
    ] {
        assert_eq!(land_from(&server, "", referer).await, "/", "{referer}");
    }
}

#[tokio::test]
async fn the_origin_param_is_configurable() {
    // `auth.oauth.origin_param` names it directly...
    let App { server, .. } = app(|o| o.origin_param = Some("origin".to_string())).await;
    let res = server
        .get("/auth/github?origin=/from-origin&return_to=/ignored")
        .await;
    let res = server.get(&visit_provider(&location!(res)).await).await;
    assert_eq!(location!(res), "/from-origin");

    let res = server.get("/auth/github?origin=//evil.example").await;
    let res = server.get(&visit_provider(&location!(res)).await).await;
    assert_eq!(location!(res), "/welcome", "still same-site only");

    // ...and otherwise follows `auth.session.return_to_param`.
    let App { server, .. } = app_full(
        SessionStoreKind::Cookie,
        |s| s.return_to_param = Some("next".to_string()),
        |_| {},
    )
    .await;
    let res = server
        .get("/me?tab=1")
        .add_header(header::ACCEPT, "text/html")
        .await;
    assert_eq!(location!(res), "/login?next=/me%3Ftab%3D1");
    let res = server.get("/auth/github?next=/me%3Ftab%3D1").await;
    let res = server.get(&visit_provider(&location!(res)).await).await;
    assert_eq!(location!(res), "/me?tab=1");
}

#[tokio::test]
async fn on_failure_sees_the_callback_request() {
    let App { server, .. } = app(|_| {}).await;
    let res = server
        .get("/auth/github/callback?error=access_denied")
        .add_header(header::ACCEPT, "application/json")
        .await;
    res.assert_json(&json!({ "error": "cancelled" }));
}

#[tokio::test]
async fn the_test_helper_signs_in_on_either_store() {
    for store in [SessionStoreKind::Cookie, SessionStoreKind::Database] {
        let App {
            mut server, ctx, ..
        } = app_with(store, |_| {}).await;
        server.get("/me").await.assert_status_unauthorized();
        loco_rs::testing::prelude::sign_in(&mut server, &ctx, "u-1")
            .await
            .unwrap();
        server.get("/me").await.assert_text("u-1");
        server.clear_cookies();
        server.get("/me").await.assert_status_unauthorized();
    }
}
