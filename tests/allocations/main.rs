//! How often a request allocates: one that reads a row, one that writes a row
//! as a signed-in user, and one that is refused. Allocations are counted on
//! the thread that serves the request, so the numbers are the same on every
//! machine. If a limit fails, find the new copies before raising it.
#![cfg(all(feature = "sqlite", feature = "auth", feature = "testing"))]

use std::{
    future::{poll_fn, Future as _},
    pin::pin,
    sync::{Arc, Mutex},
};

use axum::{
    body::Body,
    http::{header, Request},
    Router,
};
use loco_rs::{
    config::{Auth, SessionConfig},
    environment::Environment,
    logger::{Format, LogLevel},
    prelude::*,
    tests_cfg::db::AppHook,
};
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use tracing_subscriber::layer::SubscriberExt;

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

/// One statement for each of `n` posts.
async fn several(Path(n): Path<i64>) -> Result<Response> {
    for id in 1..=n {
        Post::find(id).await?;
    }
    format::text("ok")
}

async fn create(
    CurrentUser(_user): CurrentUser<User>,
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = Post::new().set(Post::title, &params.title).create().await?;
    format::json(PostView::new(&post))
}

async fn app(logged: bool) -> Router {
    let mut ctx = loco_rs::tests_cfg::app::get_app_context().await;
    if logged {
        let mut config = ctx.config.clone();
        config.logger.enable = true;
        config.logger.format = Format::Json;
        ctx = loco_rs::boot::create_context::<AppHook>(&Environment::Production, config)
            .await
            .unwrap();
    }
    // The cookie holds the time, and its digits can cost an allocation or two.
    ctx.clock
        .travel_to(chrono::DateTime::from_timestamp(1_800_000_001, 0).unwrap());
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
        "INSERT INTO posts (title) VALUES ('Hello'), ('2'), ('3'), ('4'), ('5'), ('6'), ('7'), ('8'), ('9'), ('10')",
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
    routes.get("/several/{n}", several);
    loco_rs::boot::build_router::<AppHook>(routes, ctx, Router::new()).unwrap()
}

/// The requests counted, each with a cookie of its own. What a cookie holds is random: the
/// median says what a request usually allocates.
const COOKIES: usize = 301;

/// The allocations of one request that sends `statements`, once caches are filled. Whether the
/// database's thread has answered yet when it is asked depends on the machine, and a wait
/// allocates, so each count is made that of a request which waits once for each statement: it
/// allocates two more for a wait it was spared, and one less for each further wait.
fn allocations(
    runtime: &tokio::runtime::Runtime,
    app: &Router,
    status: u16,
    statements: u64,
    request: impl Fn() -> Request<Body>,
) -> u64 {
    let mut counts: Vec<u64> = (0..COOKIES)
        .map(|_| {
            let (app, request) = (app.clone(), request());
            let mut answered = 0;
            let mut waits = 0;
            let counted = allocation_counter::measure(|| {
                let response = runtime.block_on(async {
                    let mut response = pin!(app.oneshot(request));
                    poll_fn(|cx| {
                        let polled = response.as_mut().poll(cx);
                        waits += u64::from(polled.is_pending());
                        polled
                    })
                    .await
                });
                answered = response.unwrap().status().as_u16();
            });
            assert_eq!(answered, status);
            counted.count_total + 2 * statements.saturating_sub(waits)
                - waits.saturating_sub(statements)
        })
        .collect();
    counts.sort_unstable();
    counts[COOKIES / 2]
}

/// The allocations of a read, a write and a refused write, and what nine statements more
/// allocate.
fn count(logged: bool) -> ([u64; 3], u64) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let app = runtime.block_on(app(logged));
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

    let read = allocations(&runtime, &app, 200, 1, || {
        Request::get("/posts/1").body(Body::empty()).unwrap()
    });
    let write = allocations(&runtime, &app, 200, 2, || post("New"));
    let refused = allocations(&runtime, &app, 422, 1, || post(""));
    let [one, ten] = [1, 10].map(|n| {
        allocations(&runtime, &app, 200, n, || {
            let request = Request::get(format!("/several/{n}"));
            request.body(Body::empty()).unwrap()
        })
    });
    ([read, write, refused], ten - one)
}

fn without_a_log() {
    let ([read, write, refused], nine) = count(false);
    let counted = format!("read {read}, write {write}, refused {refused}");
    println!("{counted}");
    assert!(read <= 57 && write <= 104 && refused <= 96, "{counted}");
    assert!(refused < write, "{counted}");
    assert!(nine <= 90, "{nine}");
}

/// The last line written, in room it keeps.
#[derive(Clone, Default)]
struct LastLine(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LastLine {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let mut line = self.0.lock().unwrap();
        line.clear();
        line.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The request's line, as production writes it.
fn with_the_request_line() {
    let line = LastLine::default();
    let writer = line.clone();
    let log = tracing_subscriber::registry()
        .with(loco_rs::logger::init_layer(
            move || writer.clone(),
            &Format::Json,
            false,
        ))
        .with(loco_rs::logger::init_env_filter::<AppHook>(
            None,
            &LogLevel::Info,
        ));
    let ([read, write, refused], nine) = tracing::subscriber::with_default(log, || {
        tracing::callsite::rebuild_interest_cache();
        count(true)
    });
    let counted = format!("read {read}, write {write}, refused {refused}");
    println!("{counted}");

    let line: serde_json::Value = serde_json::from_slice(&line.0.lock().unwrap()).unwrap();
    assert_eq!(line["status"], 200);
    assert_eq!(line["queries"], 10);
    assert!(line.get("sql").is_none(), "{line}");
    assert!(read <= 60 && write <= 112 && refused <= 104, "{counted}");
    // Counting a statement copies neither its text nor its values: one allocation for each, which
    // keeps the line that called it.
    println!("nine statements more: {nine}");
    assert!(nine <= 99, "{nine}");
}

/// One test, in this order: once a log has existed in the process, requests
/// without one can allocate once or twice more.
#[test]
fn a_request_allocates_no_more_than_it_did() {
    without_a_log();
    with_the_request_line();
}
