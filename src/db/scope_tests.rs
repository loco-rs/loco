//! Every request, task and background job runs with the app's database as the
//! one loco-orm statements use when none is named (`loco_orm::Current`).
//!
//! Each test gives the app a database holding a probe table, and opens a
//! second database, without it, alongside. A statement that names no database
//! finds the table only when it runs on the app's.

use std::path::Path;

use axum::{
    body::{Body, HttpBody},
    http::Request,
    response::sse::{Event, KeepAlive, Sse},
};
use chrono::{DateTime, TimeZone, Utc};
use loco_orm::{migrate::reflect::Reflect, migrate::Migrations, Current, Db};
use tokio::sync::mpsc;
use tower::ServiceExt;

use crate::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{erase_job, Queue},
    boot::{create_app, run_task, BootResult, StartMode},
    clock,
    config::{Config, WorkerMode},
    controller::{format, RouteSet},
    environment::Environment,
    jobs::{Job, Json},
    prelude::Response,
    task::{self, Task, TaskInfo, Tasks},
    tests_cfg, Error, Result,
};

const PROBE: &str = "scope_probe";

/// The instant the tests freeze the app's clock at.
fn at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2001, 2, 3, 4, 5, 6).unwrap()
}

#[derive(Clone, Copy, Debug)]
enum Backend {
    Sqlite,
    #[cfg_attr(not(feature = "postgres"), allow(dead_code))]
    Postgres,
}

/// An app context whose database holds the probe table, and the database
/// without it open alongside (no process default reaches it). Keep it alive for the test.
struct Fixture {
    ctx: AppContext,
    _default: Db,
    _pg: Option<tests_cfg::postgres::TestPostgres>,
}

async fn fixture(backend: Backend) -> Fixture {
    let mut ctx = tests_cfg::app::get_app_context().await;
    let pg = match backend {
        Backend::Sqlite => None,
        Backend::Postgres => {
            let (url, guard) = tests_cfg::postgres::setup_postgres_database().await;
            ctx.db = Db::connect(&url)
                .await
                .expect("connect to the test database");
            Some(guard)
        }
    };
    ctx.db
        .raw_connection()
        .execute(&format!("CREATE TABLE {PROBE} (id integer)"))
        .await
        .expect("create the probe table");
    // Another database open in the same process: statements must not reach it.
    let default = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory SQLite");
    Fixture {
        ctx,
        _default: default,
        _pg: pg,
    }
}

/// Whether the database statements run on when none is named is the app's.
async fn on_app_db() -> bool {
    let current = Current::get().expect("a database to run on");
    current
        .schema()
        .table_exists(PROBE)
        .await
        .expect("read the schema")
}

async fn probe_handler() -> Result<Response> {
    format::json(on_app_db().await)
}

async fn request_runs_on_the_app_database(backend: Backend) {
    let f = fixture(backend).await;
    let mut routes = RouteSet::new();
    routes.get("/probe", probe_handler);
    let router = crate::boot::build_router::<tests_cfg::db::AppHook>(
        routes,
        f.ctx.clone(),
        axum::Router::new(),
    )
    .expect("router");
    let req = Request::builder()
        .uri("/probe")
        .body(Body::empty())
        .expect("request");
    let response = router.oneshot(req).await.expect("response");
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(&body[..], b"true");
}

#[tokio::test]
async fn request_runs_on_the_app_database_sqlite() {
    request_runs_on_the_app_database(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn request_runs_on_the_app_database_postgres() {
    request_runs_on_the_app_database(Backend::Postgres).await;
}

/// What a handler's work saw: whether the app's database was current, and
/// the clock's reading.
async fn scope_view() -> String {
    format!("{} {}", on_app_db().await, clock::now().to_rfc3339())
}

async fn streaming_handler() -> Body {
    // Produced lazily, as the body is polled, after the handler has returned.
    Body::from_stream(futures_util::stream::once(async {
        Ok::<_, std::convert::Infallible>(scope_view().await)
    }))
}

async fn sse_handler(
) -> Sse<impl futures_util::Stream<Item = Result<Event, std::convert::Infallible>>> {
    Sse::new(futures_util::stream::once(async {
        Ok(Event::default().data(scope_view().await))
    }))
}

async fn streamed_body(backend: Backend, path: &str) -> String {
    let f = fixture(backend).await;
    f.ctx.clock.travel_to(at());
    let mut routes = RouteSet::new();
    routes.get("/stream", streaming_handler);
    routes.get("/sse", sse_handler);
    let router = crate::boot::build_router::<tests_cfg::db::AppHook>(
        routes,
        f.ctx.clone(),
        axum::Router::new(),
    )
    .expect("router");
    let req = Request::builder()
        .uri(path)
        .body(Body::empty())
        .expect("request");
    let response = router.oneshot(req).await.expect("response");
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    String::from_utf8(body.to_vec()).expect("utf-8 body")
}

async fn streaming_body_runs_in_the_request_scope(backend: Backend) {
    let body = streamed_body(backend, "/stream").await;
    assert_eq!(body, format!("true {}", at().to_rfc3339()));
}

#[tokio::test]
async fn streaming_body_runs_in_the_request_scope_sqlite() {
    streaming_body_runs_in_the_request_scope(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn streaming_body_runs_in_the_request_scope_postgres() {
    streaming_body_runs_in_the_request_scope(Backend::Postgres).await;
}

async fn sse_body_runs_in_the_request_scope(backend: Backend) {
    let body = streamed_body(backend, "/sse").await;
    assert!(
        body.contains(&format!("data: true {}", at().to_rfc3339())),
        "unexpected SSE body: {body:?}"
    );
}

#[tokio::test]
async fn sse_body_runs_in_the_request_scope_sqlite() {
    sse_body_runs_in_the_request_scope(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn sse_body_runs_in_the_request_scope_postgres() {
    sse_body_runs_in_the_request_scope(Backend::Postgres).await;
}

/// A router with the probe, streaming and SSE routes behind the request scope.
fn probe_router(f: &Fixture) -> axum::Router {
    let mut routes = RouteSet::new();
    routes.get("/probe", probe_handler);
    routes.get("/stream", streaming_handler);
    routes.get("/panic", panicking_stream_handler);
    crate::boot::build_router::<tests_cfg::db::AppHook>(routes, f.ctx.clone(), axum::Router::new())
        .expect("router")
}

async fn panicking_stream_handler() -> Body {
    Body::from_stream(futures_util::stream::poll_fn(
        |_| -> std::task::Poll<Option<std::result::Result<String, std::convert::Infallible>>> {
            panic!("body panics on purpose")
        },
    ))
}

async fn complete_bodies_are_not_wrapped(backend: Backend) {
    use crate::controller::scoped_body::{is_scoped, wraps};
    let f = fixture(backend).await;
    f.ctx.clock.travel_to(at());
    let get = |router: axum::Router, path: &'static str| async move {
        let req = Request::builder()
            .uri(path)
            .body(Body::empty())
            .expect("request");
        router.oneshot(req).await.expect("response")
    };
    // `#[tokio::test]` runs on one thread, so the thread-local count is this
    // test's alone.
    let before = wraps();
    let json = get(probe_router(&f), "/probe").await;
    assert!(!is_scoped(&json), "a Full body is not wrapped");
    assert_eq!(wraps(), before, "a Full body is not wrapped");
    assert!(json.body().size_hint().exact().is_some());

    let stream = get(probe_router(&f), "/stream").await;
    assert!(is_scoped(&stream), "a streaming body is wrapped");
    assert_eq!(wraps(), before + 1, "once");

    // The request scope applied a second time, as boot does: the body is
    // still wrapped once, and still served inside the scope.
    let nested = crate::controller::scope_requests(probe_router(&f), &f.ctx);
    let response = get(nested, "/stream").await;
    assert!(is_scoped(&response));
    assert_eq!(wraps(), before + 2, "nested scopes wrap a body once");
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(&body[..], format!("true {}", at().to_rfc3339()).as_bytes());
}

#[tokio::test]
async fn complete_bodies_are_not_wrapped_sqlite() {
    complete_bodies_are_not_wrapped(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn complete_bodies_are_not_wrapped_postgres() {
    complete_bodies_are_not_wrapped(Backend::Postgres).await;
}

async fn keep_alive_handler(
) -> Sse<impl futures_util::Stream<Item = Result<Event, std::convert::Infallible>>> {
    Sse::new(futures_util::stream::once(async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        Ok(Event::default().data(scope_view().await))
    }))
    .keep_alive(
        KeepAlive::new()
            .interval(std::time::Duration::from_millis(20))
            .text("ka"),
    )
}

async fn sse_keep_alive_runs_in_the_request_scope(backend: Backend) {
    let f = fixture(backend).await;
    f.ctx.clock.travel_to(at());
    let mut routes = RouteSet::new();
    routes.get("/ka", keep_alive_handler);
    let router = crate::boot::build_router::<tests_cfg::db::AppHook>(
        routes,
        f.ctx.clone(),
        axum::Router::new(),
    )
    .expect("router");
    let req = Request::builder()
        .uri("/ka")
        .body(Body::empty())
        .expect("request");
    let response = router.oneshot(req).await.expect("response");
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let body = String::from_utf8(body.to_vec()).expect("utf-8 body");
    let data = format!("data: true {}", at().to_rfc3339());
    let ka = body
        .find(": ka")
        .unwrap_or_else(|| panic!("no keep-alive: {body:?}"));
    let ev = body.find(&data).expect("the data event");
    assert!(ka < ev, "keep-alive comes before the event: {body:?}");
}

#[tokio::test]
async fn sse_keep_alive_runs_in_the_request_scope_sqlite() {
    sse_keep_alive_runs_in_the_request_scope(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn sse_keep_alive_runs_in_the_request_scope_postgres() {
    sse_keep_alive_runs_in_the_request_scope(Backend::Postgres).await;
}

async fn panicking_body_leaves_no_scope(backend: Backend) {
    let f = fixture(backend).await;
    // Concurrent tests open app databases of their own, so probe for a table
    // only this one has.
    let mark = unique_table();
    f.ctx
        .db
        .raw_connection()
        .execute(&format!("CREATE TABLE {mark} (id integer)"))
        .await
        .expect("create the marker table");
    f.ctx.clock.travel_to(at());
    let router = probe_router(&f);
    let req = Request::builder()
        .uri("/panic")
        .body(Body::empty())
        .expect("request");
    let response = router.oneshot(req).await.expect("response");
    let mut body = Box::pin(response.into_body());
    // Poll on this thread, so a scope the panic left open would be seen below.
    let mut cx = std::task::Context::from_waker(futures_util::task::noop_waker_ref());
    let polled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = HttpBody::poll_frame(body.as_mut(), &mut cx);
    }));
    assert!(polled.is_err(), "the body panicked");
    assert!(
        !resolves_to_db_with(mark).await,
        "after the panic, statements resolve to the default again"
    );
    assert_ne!(
        clock::now(),
        at(),
        "after the panic, the clock is the wall clock"
    );
}

#[tokio::test]
async fn panicking_body_leaves_no_scope_sqlite() {
    panicking_body_leaves_no_scope(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn panicking_body_leaves_no_scope_postgres() {
    panicking_body_leaves_no_scope(Backend::Postgres).await;
}

/// Sends whether its job ran on the app's database, and what the clock read.
struct ProbeJob;

impl Job for ProbeJob {
    type Args = Json<()>;

    async fn perform(ctx: &AppContext, Json(()): Json<()>) -> Result<()> {
        ctx.shared_store
            .get::<mpsc::UnboundedSender<(bool, DateTime<Utc>)>>()
            .expect("the test's channel")
            .send((on_app_db().await, clock::now()))
            .map_err(Error::wrap)
    }
}

async fn spawned_job_runs_on_the_app_database(backend: Backend) {
    let mut f = fixture(backend).await;
    f.ctx.config.workers.mode = WorkerMode::BackgroundAsync;
    let (tx, mut rx) = mpsc::unbounded_channel();
    f.ctx.shared_store.insert(tx);
    f.ctx.clock.travel_to(at());

    ProbeJob::perform_later(&f.ctx, &Json(()))
        .await
        .expect("spawn");
    assert_eq!(rx.recv().await, Some((true, at())));
}

#[tokio::test]
async fn spawned_job_runs_on_the_app_database_sqlite() {
    spawned_job_runs_on_the_app_database(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn spawned_job_runs_on_the_app_database_postgres() {
    spawned_job_runs_on_the_app_database(Backend::Postgres).await;
}

async fn queued_job_runs_on_the_app_database(backend: Backend) {
    let f = fixture(backend).await;
    let queue = Queue::empty();
    queue.scope_jobs_to(&f.ctx);
    f.ctx.clock.travel_to(at());
    let (tx, mut rx) = mpsc::unbounded_channel();
    f.ctx.shared_store.insert(tx);
    // What `Queue::register_job` hands the queue backend, run as a worker
    // process runs it: on a task of its own, outside any scope. The job is
    // never enqueued inside a clock scope: only the travelled `ctx.clock`
    // (via `scope_jobs_to`) gives it `at`.
    let handler = erase_job::<ProbeJob>(f.ctx.clone(), queue.job_scope());
    tokio::spawn(handler("job".to_string(), serde_json::Value::Null))
        .await
        .expect("join")
        .expect("job");
    assert_eq!(rx.recv().await, Some((true, at())));
}

#[tokio::test]
async fn queued_job_runs_on_the_app_database_sqlite() {
    queued_job_runs_on_the_app_database(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn queued_job_runs_on_the_app_database_postgres() {
    queued_job_runs_on_the_app_database(Backend::Postgres).await;
}

/// Sends whether its job ran on the app's database, then panics.
struct PanickingJob;

impl Job for PanickingJob {
    type Args = Json<()>;

    async fn perform(ctx: &AppContext, Json(()): Json<()>) -> Result<()> {
        ctx.shared_store
            .get::<mpsc::UnboundedSender<bool>>()
            .expect("the test's channel")
            .send(on_app_db().await)
            .map_err(Error::wrap)?;
        panic!("job panics on purpose");
    }
}

async fn panicking_job_leaves_no_scope(backend: Backend) {
    let f = fixture(backend).await;
    let mark = unique_table();
    f.ctx
        .db
        .raw_connection()
        .execute(&format!("CREATE TABLE {mark} (id integer)"))
        .await
        .expect("create the marker table");
    let queue = Queue::empty();
    queue.scope_jobs_to(&f.ctx);
    let (tx, mut rx) = mpsc::unbounded_channel();
    f.ctx.shared_store.insert(tx);
    let handler = erase_job::<PanickingJob>(f.ctx.clone(), queue.job_scope());
    // Run on this task, so a scope the panic left open would be seen below.
    let result = handler("job".to_string(), serde_json::Value::Null).await;
    assert!(result.is_err(), "the panic is reported as the job's error");
    assert_eq!(rx.recv().await, Some(true));
    assert!(
        !resolves_to_db_with(mark).await,
        "after the panic, statements resolve to the default again"
    );
}

#[tokio::test]
async fn panicking_job_leaves_no_scope_sqlite() {
    panicking_job_leaves_no_scope(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn panicking_job_leaves_no_scope_postgres() {
    panicking_job_leaves_no_scope(Backend::Postgres).await;
}

/// Fails unless it runs on the app's database, with the app's clock.
struct ProbeTask;

impl Task for ProbeTask {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "probe".to_string(),
            detail: "check the database it runs on".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        if !on_app_db().await {
            return Err(Error::string("the task ran on another database"));
        }
        if clock::now() != at() {
            return Err(Error::string("the task did not run on the app's clock"));
        }
        Ok(())
    }
}

struct ProbeApp;

impl Hooks for ProbeApp {
    fn app_name() -> &'static str {
        "PROBE"
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(_routes: &mut RouteSet) {}

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        Box::pin(create_app::<Self>(mode, environment, config)).await
    }

    fn tasks(tasks: &mut Tasks) {
        tasks.register(ProbeTask);
    }

    fn migrations() -> Migrations {
        Migrations::new()
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _base: &Path) -> Result<()> {
        Ok(())
    }
}

async fn task_runs_on_the_app_database(backend: Backend) {
    let f = fixture(backend).await;
    f.ctx.clock.travel_to(at());
    let vars = task::Vars::default();
    run_task::<ProbeApp>(&f.ctx, Some(&"probe".to_string()), &vars)
        .await
        .expect("the task runs on the app's database");
}

#[tokio::test]
async fn task_runs_on_the_app_database_sqlite() {
    task_runs_on_the_app_database(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn task_runs_on_the_app_database_postgres() {
    task_runs_on_the_app_database(Backend::Postgres).await;
}

/// A table name no other test's database has.
fn unique_table() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("spawn_mark_{}_{n}", std::process::id())
}

/// Whether the database statements run on when none is named holds `table`;
/// false when none resolves.
async fn resolves_to_db_with(table: String) -> bool {
    match Current::get() {
        Ok(current) => current.schema().table_exists(&table).await.unwrap_or(false),
        Err(_) => false,
    }
}

async fn spawn_runs_on_the_spawning_database(backend: Backend) {
    let f = fixture(backend).await;
    // Concurrent tests open app databases of their own (with their own probe
    // table), so this test marks its app database with a table only it has,
    // and probes for that.
    let mark = unique_table();
    f.ctx
        .db
        .raw_connection()
        .execute(&format!("CREATE TABLE {mark} (id integer)"))
        .await
        .expect("create the marker table");
    let (spawned, bare) = f
        .ctx
        .db
        .scope(async {
            let spawned = crate::spawn(resolves_to_db_with(mark.clone()))
                .await
                .expect("join");
            let bare = tokio::spawn(resolves_to_db_with(mark.clone()))
                .await
                .expect("join");
            (spawned, bare)
        })
        .await;
    assert!(spawned, "loco_rs::spawn keeps the app database");
    assert!(!bare, "a bare tokio::spawn loses it");
}

#[tokio::test]
async fn spawn_runs_on_the_spawning_database_sqlite() {
    spawn_runs_on_the_spawning_database(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn spawn_runs_on_the_spawning_database_postgres() {
    spawn_runs_on_the_spawning_database(Backend::Postgres).await;
}

/// The probe table's visible rows, counted through the statement's
/// affected-row count.
async fn probe_rows(current: &Current) -> u64 {
    loco_orm::raw::execute(&format!("UPDATE {PROBE} SET id = id"))
        .run()
        .on(current)
        .await
        .expect("count the probe rows")
}

/// What a task spawned inside the block saw: the probe table, and its rows.
async fn spawned_view() -> (bool, u64) {
    let current = Current::get().expect("a database to run on");
    let exists = current
        .schema()
        .table_exists(PROBE)
        .await
        .expect("read the schema");
    (exists, probe_rows(&current).await)
}

async fn spawn_in_a_transaction_runs_on_its_pool(backend: Backend) {
    let f = fixture(backend).await;
    let task = f
        .ctx
        .db
        .scope(loco_orm::transaction(async |cur| {
            loco_orm::raw::execute(&format!("INSERT INTO {PROBE} (id) VALUES (1)"))
                .run()
                .on(cur)
                .await?;
            let task = crate::spawn(spawned_view());
            if matches!(backend, Backend::Postgres) {
                // The task has its own connection: it runs while the block is
                // open, and the uncommitted row is not visible to it.
                assert_eq!(task.await.expect("join"), (true, 0));
                return Ok::<_, loco_orm::Error>(None);
            }
            // SQLite in memory has one connection, held by the block, so the
            // task can only run once the block commits.
            Ok(Some(task))
        }))
        .await
        .expect("transaction");
    if let Some(task) = task {
        assert_eq!(task.await.expect("join"), (true, 1));
    }
}

#[tokio::test]
async fn spawn_in_a_transaction_runs_on_its_pool_sqlite() {
    spawn_in_a_transaction_runs_on_its_pool(Backend::Sqlite).await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn spawn_in_a_transaction_runs_on_its_pool_postgres() {
    spawn_in_a_transaction_runs_on_its_pool(Backend::Postgres).await;
}

/// A comment naming the request makes each statement a new one, so nothing is
/// kept prepared. One naming the action alone does not.
#[tokio::test]
async fn a_request_id_in_the_query_tags_turns_prepared_statements_off() {
    for (tags, request_id, prepared) in [
        (false, false, true),
        (true, false, true),
        (false, true, true),
        (true, true, false),
    ] {
        let mut config = crate::tests_cfg::config::test_config().database;
        config.uri = "sqlite::memory:".to_string();
        config.query_log_tags = tags;
        config.query_log_request_id = request_id;
        let db = super::open(&config, &crate::clock::Clock::system())
            .await
            .expect("the database");
        assert_eq!(
            db.prepared_statements_enabled(),
            prepared,
            "{tags} {request_id}"
        );
    }
}
