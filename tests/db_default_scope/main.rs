//! Seed, boot hooks and the test helpers run inside the app's own database scope: with the
//! process default pointing at another database, a statement that names no database still
//! lands in the app's.
//!
//! Runs on SQLite always and on PostgreSQL when `ORM_PG_URL` is set.
#![cfg(loco_db)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path as FsPath;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use async_trait::async_trait;
use axum::Router as AxumRouter;
use loco_orm::migrate::{Change, Migrations, Schema};
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::Queue,
    boot::{create_app, run_db, BootResult, RunDbCommand, StartMode},
    config::Config,
    controller::AppRoutes,
    db,
    environment::Environment,
    prelude::*,
    task::Tasks,
    testing,
    tests_cfg::config::test_config,
};

#[model(table_name = "scope_marks")]
pub struct Mark {
    pub id: Id<Mark>,
    pub source: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct CreateMarks;
impl Change for CreateMarks {
    fn change(&self, s: &mut Schema) {
        s.create_table("scope_marks", |t| {
            t.id();
            t.string("source");
            t.timestamps();
        });
    }
}

/// The "other" database. Every hook makes it the process default first, then writes a row
/// that names no database: the row must still land in the app's own.
static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static OTHER: Mutex<Option<Db>> = Mutex::new(None);

async fn mark(source: &str) -> Result<()> {
    let other = OTHER.lock().unwrap().clone();
    if let Some(other) = other {
        other.set_default();
    }
    Mark::new().set(Mark::source, source).create().await?;
    Ok(())
}

pub struct ScopeApp;

struct ScopeInit;

#[async_trait]
impl Initializer for ScopeInit {
    fn name(&self) -> String {
        "scope_init".to_string()
    }

    async fn before_run(&self, _ctx: &AppContext) -> Result<()> {
        mark("initializer_before_run").await
    }

    async fn after_routes(&self, router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
        mark("initializer_after_routes").await?;
        Ok(router)
    }
}

#[async_trait]
impl Hooks for ScopeApp {
    fn app_name() -> &'static str {
        "db_default_scope"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        // The tables do not exist yet (`converge` migrates after the context is built), so
        // this hook makes a table of its own.
        let other = OTHER.lock().unwrap().clone();
        if let Some(other) = other {
            other.set_default();
        }
        loco_orm::raw::execute("CREATE TABLE IF NOT EXISTS after_ctx_marks (id INTEGER)")
            .run()
            .await?;
        Ok(ctx)
    }

    async fn load_config(_env: &Environment) -> Result<Config> {
        Ok(CONFIG.lock().unwrap().clone().expect("a config"))
    }

    async fn before_run(_ctx: &AppContext) -> Result<()> {
        mark("before_run").await
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![Box::new(ScopeInit)])
    }

    async fn after_routes(router: AxumRouter, _ctx: &AppContext) -> Result<AxumRouter> {
        mark("after_routes").await?;
        Ok(router)
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::empty()
    }

    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(_tasks: &mut Tasks) {}

    fn migrations() -> Migrations {
        Migrations::new().add(20_240_101_000_001, "create_marks", CreateMarks)
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        let other = OTHER.lock().unwrap().clone();
        if let Some(other) = other {
            other.set_default();
        }
        Mark::query().all_rows().delete_all().await?;
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &FsPath) -> Result<()> {
        mark("seed").await
    }
}

#[derive(Clone, Copy, Debug)]
enum Dialect {
    Sqlite,
    Postgres,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// One database, dropped (a file removed, a database dropped) at the end.
struct TestDb {
    uri: String,
    admin_uri: Option<String>,
    name: String,
}

impl TestDb {
    async fn new(dialect: Dialect) -> Option<Self> {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let name = format!("db_default_scope_{}_{n}", std::process::id());
        match dialect {
            Dialect::Sqlite => {
                let path = std::env::temp_dir().join(format!("{name}.db"));
                Some(Self {
                    uri: format!("sqlite://{}?mode=rwc", path.display()),
                    admin_uri: None,
                    name,
                })
            }
            Dialect::Postgres => {
                let base = std::env::var("ORM_PG_URL").ok()?;
                let (prefix, _) = base.rsplit_once('/').expect("ORM_PG_URL has a database");
                let uri = format!("{prefix}/{name}");
                db::create(&uri).await.expect("create the database");
                Some(Self {
                    uri,
                    admin_uri: Some(format!("{prefix}/postgres")),
                    name,
                })
            }
        }
    }

    fn config(&self) -> Config {
        let mut config = test_config();
        config.database.uri = self.uri.clone();
        config.database.min_connections = 1;
        config.database.max_connections = 4;
        config.database.connect_timeout = 5000;
        config.database.auto_migrate = true;
        config
    }

    async fn drop_db(self) {
        if let Some(admin_uri) = self.admin_uri {
            let admin = Db::connect(&admin_uri).await.expect("admin connection");
            let sql = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.name);
            loco_orm::raw::execute(&sql)
                .run()
                .on(&admin)
                .await
                .expect("drop");
            admin.close().await;
        } else if let Some(path) = self.uri.strip_prefix("sqlite://") {
            let path = path.trim_end_matches("?mode=rwc");
            let _ = std::fs::remove_file(path);
            let _ = std::fs::remove_file(format!("{path}-wal"));
            let _ = std::fs::remove_file(format!("{path}-shm"));
        }
    }
}

async fn sources(db: &Db) -> Vec<String> {
    let mut rows: Vec<String> = Mark::query()
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.source)
        .collect();
    rows.sort();
    rows
}

async fn check(dialect: Dialect) {
    let _serial = SERIAL.lock().await;
    let Some(a) = TestDb::new(dialect).await else {
        return;
    };
    let b = TestDb::new(dialect).await.unwrap();

    // The other database, migrated and made the default by every hook.
    let other = Db::connect(&b.uri).await.unwrap();
    db::migrate::<ScopeApp>(&other).await.unwrap();
    *OTHER.lock().unwrap() = Some(other.clone());

    *CONFIG.lock().unwrap() = Some(a.config());

    // Boot hooks.
    let boot = ScopeApp::boot(StartMode::ServerOnly, &Environment::Test, a.config())
        .await
        .expect("boot");
    let ctx = boot.app_context.clone();
    assert_eq!(
        sources(&ctx.db).await,
        [
            "after_routes",
            "before_run",
            "initializer_after_routes",
            "initializer_before_run"
        ]
    );
    assert!(
        sources(&other).await.is_empty(),
        "boot hooks used the default"
    );
    let insert = "INSERT INTO after_ctx_marks (id) VALUES (1)";
    loco_orm::raw::execute(insert)
        .run()
        .on(&ctx.db)
        .await
        .expect("after_context made its table in the app's database");
    loco_orm::raw::execute(insert)
        .run()
        .on(&other)
        .await
        .expect_err("after_context made its table in the default database");

    // `testing::db::seed`, then `cargo loco db seed` (run_db).
    testing::db::seed::<ScopeApp>(&ctx).await.unwrap();
    run_db::<ScopeApp>(
        &ctx,
        RunDbCommand::Seed {
            reset: false,
            from: "src/fixtures".into(),
            dump: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        sources(&ctx.db)
            .await
            .iter()
            .filter(|s| *s == "seed")
            .count(),
        2
    );
    assert!(sources(&other).await.is_empty(), "seed used the default");

    // Truncate: the hook deletes with no database named; it must empty the app's.
    other.set_default();
    Mark::new()
        .set(Mark::source, "keep")
        .create()
        .on(&other)
        .await
        .unwrap();
    run_db::<ScopeApp>(&ctx, RunDbCommand::Truncate)
        .await
        .unwrap();
    assert!(
        sources(&ctx.db).await.is_empty(),
        "truncate missed the app's database"
    );
    assert_eq!(sources(&other).await, ["keep"]);
    Mark::query()
        .all_rows()
        .delete_all()
        .on(&other)
        .await
        .unwrap();

    // The request helper: the callback runs in the app's scope.
    // (this boots the app again on the same database: its hooks leave rows there too)
    Mark::query()
        .all_rows()
        .delete_all()
        .on(&ctx.db)
        .await
        .unwrap();
    testing::request::request_with_config::<ScopeApp, _, _>(
        testing::request::RequestConfig::default(),
        |_server, ctx| async move {
            other_default();
            Mark::new()
                .set(Mark::source, "callback")
                .create()
                .await
                .unwrap();
            assert!(sources(&ctx.db).await.contains(&"callback".to_string()));
        },
    )
    .await;
    assert!(
        sources(&other).await.is_empty(),
        "the callback used the default"
    );

    boot.app_context.db.close().await;
    other.close().await;
    *OTHER.lock().unwrap() = None;
    a.drop_db().await;
    b.drop_db().await;
}

fn other_default() {
    let other = OTHER.lock().unwrap().clone();
    other.expect("the other database").set_default();
}

#[tokio::test]
async fn sqlite_default_scope() {
    check(Dialect::Sqlite).await;
}

#[tokio::test]
async fn postgres_default_scope() {
    check(Dialect::Postgres).await;
}
