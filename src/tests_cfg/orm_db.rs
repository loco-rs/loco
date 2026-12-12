//! Database fixtures for the unit tests under loco-orm (the Sea-ORM ones are in `db.rs`).

use std::path::Path;

use async_trait::async_trait;
use loco_orm::{migrate::Migrations, Db};

use crate::{
    app::{AppContext, Hooks, Initializer},
    bgworker::Queue,
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    environment::Environment,
    task::Tasks,
    Result,
};

/// An in-memory SQLite database, for tests that need an `AppContext` but no tables.
///
/// # Panics
/// When the in-memory database cannot be opened.
pub async fn dummy_connection() -> Db {
    Db::connect("sqlite::memory:").await.unwrap()
}

/// A database handle whose pool is closed: every statement on it, `ping` included, fails.
///
/// # Panics
/// When the in-memory database cannot be opened.
pub async fn fail_connection() -> Db {
    let db = dummy_connection().await;
    db.close().await;
    db
}

#[derive(Debug)]
pub struct AppHook;

#[async_trait]
impl Hooks for AppHook {
    fn app_version() -> String {
        "test".to_string()
    }

    fn app_name() -> &'static str {
        "TEST"
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes()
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
        tasks.register(super::task::Foo);
        tasks.register(super::task::ParseArgs);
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
