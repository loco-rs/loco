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
