//! A statement in a bare `tokio::spawn` has no database, and nobody awaits the
//! task: its error goes to `ctx.errors` by itself.
//!
//! In a binary of its own: the app that booted last takes these errors.
#![cfg(all(feature = "testing", feature = "sqlite"))]
#![allow(clippy::unwrap_used, reason = "test code")]

use std::sync::{Arc, Mutex};

use loco_rs::{
    app::Hooks,
    boot::{create_app, BootResult, StartMode},
    config::Config,
    environment::Environment,
    error_reporter::{ErrorReport, ErrorReporter, ErrorSink},
    prelude::*,
    tests_cfg::config::test_config,
};

#[model(crate = loco_rs::orm)]
pub struct Post {
    pub id: Id<Post>,
}

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<ErrorReport>>>);

impl ErrorSink for Seen {
    fn name(&self) -> &'static str {
        "seen"
    }

    fn report(&self, report: &ErrorReport) {
        self.0.lock().unwrap().push(report.clone());
    }
}

struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        "dropped_statement"
    }

    async fn boot(mode: StartMode, env: &Environment, config: Config) -> Result<BootResult> {
        create_app::<Self>(mode, env, config).await
    }

    async fn after_context(mut ctx: AppContext) -> Result<AppContext> {
        ctx.errors = ErrorReporter::new(vec!["seen".to_string()]);
        Ok(ctx)
    }

    fn routes(_routes: &mut RouteSet) {}

    fn migrations() -> loco_rs::orm::migrate::Migrations {
        loco_rs::orm::migrate::Migrations::new()
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &std::path::Path) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_dropped_scope_error_is_reported_once_and_a_handled_one_is_not() {
    let mut config = test_config();
    config.database.uri = "sqlite::memory:".to_string();
    let ctx = App::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .unwrap()
        .app_context;
    let seen = Seen::default();
    ctx.errors.register(seen.clone());
    let reports = || seen.0.lock().unwrap().len();

    // Awaited, and its error read: whoever reads it deals with it.
    let handled = tokio::spawn(async { Post::query().count().await }).await;
    let message = handled.unwrap().unwrap_err().to_string();
    assert!(message.contains("no database in scope"), "{message}");
    assert_eq!(reports(), 0);

    // The handle is dropped, and the task's result with it.
    let line = line!() + 1;
    drop(tokio::spawn(async { Post::query().count().await }));
    for _ in 0..200 {
        if reports() > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let seen = seen.0.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].handled);
    assert!(
        seen[0].message.contains("Loco's `spawn`"),
        "{}",
        seen[0].message
    );
    let place = seen[0].context["place"].as_str().unwrap();
    // A build with debug information may have inlined the function, which leaves its line.
    assert!(
        place.starts_with("dropped_statement::a_dropped")
            || place.ends_with(&format!("tests/dropped_statement.rs:{line}")),
        "{place}"
    );
}
