//! Travelling `ctx.clock` in a test moves the time that handlers, and the
//! ctx-less framework code they call, see.
use chrono::{TimeZone, Utc};
use loco_rs::{prelude::*, tests_cfg};

use crate::infra_cfg;

async fn get_text(port: i32, path: &str) -> String {
    let res = reqwest::get(format!("{}{path}", get_base_url_port(port)))
        .await
        .expect("Valid response");
    assert_eq!(res.status(), 200);
    res.text().await.expect("text response")
}

#[tokio::test]
async fn clock_travels_through_requests() {
    let ctx = tests_cfg::app::get_app_context().await;
    let clock = ctx.clock.clone();

    #[allow(clippy::items_after_statements)]
    async fn action(State(clock): State<Clock>) -> Result<Response> {
        // The free function reads the request's clock; `State<Clock>` is the
        // same clock. (Off a frozen clock two reads differ by the time between
        // them, so compare within a second.)
        let (free, state) = (loco_rs::clock::now(), clock.now());
        assert!((free - state).num_seconds().abs() < 1);
        format::text(&loco_rs::clock::now().to_rfc3339())
    }

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let t = Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap();
    clock.travel_to(t);
    assert_eq!(get_text(port, "").await, t.to_rfc3339());

    clock.travel(chrono::Duration::hours(2));
    assert_eq!(
        get_text(port, "").await,
        (t + chrono::Duration::hours(2)).to_rfc3339()
    );

    clock.travel_back();
    assert_ne!(get_text(port, "").await, t.to_rfc3339());

    handle.abort();
}

#[cfg(feature = "auth")]
#[tokio::test]
async fn jwt_expires_when_the_clock_travels() {
    use loco_rs::auth::jwt::JWT;

    const SECRET: &str = "PqRwLF2rhHe8J22oBeHy";

    let ctx = tests_cfg::app::get_app_context().await;
    let clock = ctx.clock.clone();

    #[allow(clippy::items_after_statements)]
    async fn action(Path(token): Path<String>) -> Result<Response> {
        let valid = JWT::new(SECRET).validate(&token).is_ok();
        format::text(if valid { "valid" } else { "expired" })
    }

    let port = get_available_port().await;
    let handle =
        infra_cfg::server::start_with_route(ctx, "/{token}", get(action), Some(port)).await;

    clock.freeze();
    let token = clock
        .scope(async {
            JWT::new(SECRET)
                .generate_token(60, "pid".to_string(), serde_json::Map::new())
                .unwrap()
        })
        .await;
    assert_eq!(get_text(port, &token).await, "valid");
    clock.travel(chrono::Duration::seconds(61));
    assert_eq!(get_text(port, &token).await, "expired");

    handle.abort();
}

#[cfg(feature = "cache_inmem")]
#[tokio::test]
async fn cache_entries_expire_when_the_clock_travels() {
    let ctx = tests_cfg::app::get_app_context().await;
    let clock = ctx.clock.clone();
    let cache = ctx.cache.clone();

    #[allow(clippy::items_after_statements)]
    async fn action(State(ctx): State<AppContext>) -> Result<Response> {
        let hit: Option<String> = ctx.cache.get("key").await?;
        format::text(hit.as_deref().unwrap_or("miss"))
    }

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    clock.freeze();
    cache
        .insert_with_expiry("key", "hit", std::time::Duration::from_secs(10))
        .await
        .unwrap();
    assert_eq!(get_text(port, "").await, "hit");
    clock.travel(chrono::Duration::seconds(11));
    assert_eq!(get_text(port, "").await, "miss");

    handle.abort();
}

/// Sessions end when the clock passes their expiry: the cookie store's
/// sealed expiry (`max_age`) and the database store's `ttl` alike, seen by
/// `CurrentUser` and `MaybeCurrentUser` on a real request.
#[cfg(all(feature = "auth_session", feature = "with-db"))]
mod session_expiry {
    use loco_rs::{
        auth::session::{CurrentUser, MaybeCurrentUser, Session},
        config::{Auth, SessionConfig, SessionStoreKind},
        controller::AppRoutes,
        prelude::*,
        tests_cfg::db::AppHook,
        TestServer,
    };

    async fn login(session: Session) -> Result<Response> {
        Ok((session.renew().set_user_id("alice"), format::text("in")?).into_response())
    }

    async fn me(CurrentUser(id): CurrentUser<String>) -> Result<Response> {
        format::text(&id)
    }

    async fn maybe(MaybeCurrentUser(id): MaybeCurrentUser<String>) -> Result<Response> {
        format::text(id.as_deref().unwrap_or("anonymous"))
    }

    async fn app(store: SessionStoreKind) -> (TestServer, Clock) {
        let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
        ctx.config.auth = Some(Auth {
            session: Some(SessionConfig {
                secret: Some("an-integration-test-secret-that-is-long-enough".to_string()),
                store,
                max_age: Some(60),
                ttl: Some(60),
                ..Default::default()
            }),
            ..Default::default()
        });
        let clock = ctx.clock.clone();
        let router = AppRoutes::empty()
            .add_route(
                Routes::new()
                    .add("/login", get(login))
                    .add("/me", get(me))
                    .add("/maybe", get(maybe)),
            )
            .to_router::<AppHook>(ctx, axum::Router::new())
            .unwrap();
        let server = TestServer::builder().save_cookies().build(router).unwrap();
        (server, clock)
    }

    async fn expires_when_the_clock_travels(store: SessionStoreKind) {
        let (server, clock) = app(store).await;
        clock.freeze();
        server.get("/login").await.assert_text("in");
        server.get("/me").await.assert_text("alice");

        clock.travel(chrono::Duration::seconds(30));
        server.get("/maybe").await.assert_text("alice");

        clock.travel(chrono::Duration::seconds(61));
        server.get("/me").await.assert_status_unauthorized();
        server.get("/maybe").await.assert_text("anonymous");
    }

    #[tokio::test]
    async fn a_cookie_session_expires_when_the_clock_travels() {
        expires_when_the_clock_travels(SessionStoreKind::Cookie).await;
    }

    #[tokio::test]
    async fn a_database_session_expires_when_the_clock_travels() {
        expires_when_the_clock_travels(SessionStoreKind::Database).await;
    }
}
