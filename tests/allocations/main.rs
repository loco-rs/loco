//! How often a request allocates: one that reads a row, one that writes a row
//! as a signed-in user, and one that is refused. Allocations are counted on
//! the thread that serves the request, so the numbers are the same on every
//! machine. If a limit fails, find the new copies before raising it.
#![cfg(all(feature = "sqlite", feature = "auth", feature = "testing"))]

use axum::{
    body::Body,
    http::{header, Request},
    Router,
};
use loco_rs::{
    config::{Auth, SessionConfig},
    prelude::*,
    tests_cfg::db::AppHook,
};
use serde::{Deserialize, Serialize};
use tower::ServiceExt;

#[model(crate = loco_rs::orm)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[async_trait]
impl SessionUser for User {
    async fn find_by_session_id(_ctx: &AppContext, id: &str) -> Result<Option<Self>> {
        let Ok(id) = id.parse::<i64>() else {
            return Ok(None);
        };
        Ok(User::find_by(User::id.eq(Id::from(id))).await?)
    }
}

#[model(crate = loco_rs::orm)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence)]
    pub title: String,
}

#[derive(Serialize)]
struct PostView<'a> {
    id: Id<Post>,
    title: &'a str,
}

impl<'a> PostView<'a> {
    fn new(post: &'a Post) -> Self {
        Self {
            id: post.id,
            title: &post.title,
        }
    }
}

#[derive(Deserialize)]
struct PostParams {
    title: String,
}

async fn sign_in(session: Session) -> Result<Response> {
    Ok((session.set_user_id("1"), format::text("ok")?).into_response())
}

async fn show(Path(id): Path<i64>) -> Result<Response> {
    format::json(PostView::new(&Post::find(id).await?))
}

async fn create(
    CurrentUser(_user): CurrentUser<User>,
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = Post::new().set(Post::title, &params.title).create().await?;
    format::json(PostView::new(&post))
}

async fn app() -> Router {
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    ctx.config.auth = Some(Auth {
        session: Some(SessionConfig {
            secret: Some("an-integration-test-secret-that-is-long-enough".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    });
    for sql in [
        "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "CREATE TABLE posts (id INTEGER PRIMARY KEY, title TEXT NOT NULL)",
        "INSERT INTO users (name) VALUES ('Ada')",
        "INSERT INTO posts (title) VALUES ('Hello')",
    ] {
        ctx.db
            .scope(loco_rs::orm::raw::execute(sql).run())
            .await
            .unwrap();
    }
    let mut routes = RouteSet::new();
    routes.get("/sign_in", sign_in);
    routes.get("/posts/{id}", show);
    routes.post("/posts", create);
    loco_rs::boot::build_router::<AppHook>(routes, ctx, Router::new()).unwrap()
}

/// The requests counted, each with a cookie of its own. What a cookie holds is random, and
/// whether the database's thread has answered yet when it is asked is too: the median says
/// what a request usually allocates.
const COOKIES: usize = 301;

/// The allocations of one request, once caches are filled.
fn allocations(
    runtime: &tokio::runtime::Runtime,
    app: &Router,
    status: u16,
    request: impl Fn() -> Request<Body>,
) -> u64 {
    let mut counts: Vec<u64> = (0..COOKIES)
        .map(|_| {
            let (app, request) = (app.clone(), request());
            let mut answered = 0;
            let counted = allocation_counter::measure(|| {
                let response = runtime.block_on(app.oneshot(request)).unwrap();
                answered = response.status().as_u16();
            });
            assert_eq!(answered, status);
            counted.count_total
        })
        .collect();
    counts.sort_unstable();
    counts[COOKIES / 2]
}

#[test]
fn a_request_allocates_no_more_than_it_did() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let app = runtime.block_on(app());
    let cookies: Vec<_> = (0..COOKIES)
        .map(|_| {
            let signed_in = Request::get("/sign_in").body(Body::empty()).unwrap();
            let response = runtime.block_on(app.clone().oneshot(signed_in)).unwrap();
            response.headers()[header::SET_COOKIE].clone()
        })
        .collect();
    let next = std::cell::Cell::new(0);
    let post = |title: &str| {
        next.set((next.get() + 1) % cookies.len());
        Request::post("/posts")
            .header(header::COOKIE, &cookies[next.get()])
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!(r#"{{"title":"{title}"}}"#)))
            .unwrap()
    };

    let read = allocations(&runtime, &app, 200, || {
        Request::get("/posts/1").body(Body::empty()).unwrap()
    });
    let write = allocations(&runtime, &app, 200, || post("New"));
    let refused = allocations(&runtime, &app, 422, || post(""));

    let counted = format!("read {read}, write {write}, refused {refused}");
    println!("{counted}");
    assert!(read <= 90 && write <= 146, "{counted}");
    assert!(refused < write, "{counted}");
}
