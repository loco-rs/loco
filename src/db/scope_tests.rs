//! Every request, task and background job runs with the app's database as the
//! one loco-orm statements use when none is named (`loco_orm::Current`).
//!
//! Each test gives the app a database holding a probe table, and makes a
//! second database, without it, the process default. A statement that names
//! no database finds the table only when it runs on the app's.

use std::path::Path;

use async_trait::async_trait;
use axum::{body::Body, http::Request, routing::get};
use loco_orm::{migrate::reflect::Reflect, migrate::Migrations, Current, Db};
use tokio::sync::mpsc;
use tower::ServiceExt;

use crate::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{erase_worker, BackgroundWorker, Queue},
    boot::{create_app, run_task, BootResult, StartMode},
    config::{Config, WorkerMode},
    controller::{format, AppRoutes, Routes},
    environment::Environment,
    prelude::Response,
    task::{self, Task, TaskInfo, Tasks},
    tests_cfg, Error, Result,
};

const PROBE: &str = "scope_probe";

#[derive(Clone, Copy, Debug)]
enum Backend {
    Sqlite,
    #[cfg_attr(not(feature = "postgres"), allow(dead_code))]
    Postgres,
}

/// An app context whose database holds the probe table, and the database
/// without it that is the process default. Keep it alive for the test.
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
    let default = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory SQLite");
    default.set_default();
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
    let router = AppRoutes::empty()
        .add_route(Routes::new().add("/probe", get(probe_handler)))
        .to_router::<tests_cfg::db::AppHook>(f.ctx.clone(), axum::Router::new())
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

/// Sends whether its job ran on the app's database.
struct ProbeWorker(mpsc::UnboundedSender<bool>);

#[async_trait]
impl BackgroundWorker<()> for ProbeWorker {
    fn build(ctx: &AppContext) -> Self {
        Self(
            ctx.shared_store
                .get::<mpsc::UnboundedSender<bool>>()
                .expect("the test's channel"),
        )
    }

    async fn perform(&self, (): ()) -> Result<()> {
        self.0.send(on_app_db().await).map_err(Error::wrap)
    }
}

async fn spawned_job_runs_on_the_app_database(backend: Backend) {
    let mut f = fixture(backend).await;
    f.ctx.config.workers.mode = WorkerMode::BackgroundAsync;
    let (tx, mut rx) = mpsc::unbounded_channel();
    f.ctx.shared_store.insert(tx);

    ProbeWorker::perform_later(&f.ctx, ()).await.expect("spawn");
    assert_eq!(rx.recv().await, Some(true));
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
    queue.scope_jobs_to(&f.ctx.db);
    let (tx, mut rx) = mpsc::unbounded_channel();
    // What `Queue::register` hands the queue backend, run as a worker
    // process runs it: on a task of its own, outside any scope.
    let handler = erase_worker(ProbeWorker(tx), queue.job_scope());
    tokio::spawn(handler("job".to_string(), serde_json::Value::Null))
        .await
        .expect("join")
        .expect("job");
    assert_eq!(rx.recv().await, Some(true));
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
struct PanickingWorker(mpsc::UnboundedSender<bool>);

#[async_trait]
impl BackgroundWorker<()> for PanickingWorker {
    fn build(_ctx: &AppContext) -> Self {
        unreachable!("the test builds it")
    }

    async fn perform(&self, (): ()) -> Result<()> {
        self.0.send(on_app_db().await).map_err(Error::wrap)?;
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
    queue.scope_jobs_to(&f.ctx.db);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handler = erase_worker(PanickingWorker(tx), queue.job_scope());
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

/// Fails unless it runs on the app's database.
struct ProbeTask;

#[async_trait]
impl Task for ProbeTask {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "probe".to_string(),
            detail: "check the database it runs on".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, _vars: &task::Vars) -> Result<()> {
        if on_app_db().await {
            Ok(())
        } else {
            Err(Error::string("the task ran on another database"))
        }
    }
}

struct ProbeApp;

#[async_trait]
impl Hooks for ProbeApp {
    fn app_name() -> &'static str {
        "PROBE"
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::empty()
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        Box::pin(create_app::<Self>(mode, environment, config)).await
    }

    async fn connect_workers(_ctx: &AppContext, _q: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(tasks: &mut Tasks) {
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
    // The process default is global, and a concurrent test may make its own
    // app database (with its own probe table) the default. So this test marks
    // its app database with a table only it has, and probes for that.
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
