use crate::{
    app::{AppContext, Components, SharedStore},
    cache,
    environment::Environment,
    storage::{self, Storage},
    tests_cfg::config::test_config,
};

/// An `AppContext` for tests: in-memory SQLite, cache and storage, no queue.
///
/// # Panics
/// When the in-memory database cannot be opened.
pub async fn get_app_context() -> AppContext {
    let clock = crate::clock::Clock::system();
    // In-memory cache for tests.
    let cache = cache::Cache::new(Box::new(
        // Use explicit capacity instead of default; expiry follows the context's clock.
        cache::drivers::inmem::Inmem::new(32 * 1024 * 1024).with_clock(clock.clone()),
    ));

    Components {
        environment: Environment::Test,
        #[cfg(loco_db)]
        db: loco_orm::Db::connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite"),
        queue_provider: None,
        config: test_config(),
        #[cfg(feature = "mailer")]
        mailer: crate::mailer::EmailSender::unconfigured(),
        storage: Storage::single(storage::drivers::mem::new()).into(),
        cache: cache.into(),
        shared_store: std::sync::Arc::new(SharedStore::default()),
        clock,
        routes: crate::controller::RouteTable::default(),
        errors: crate::error_reporter::ErrorReporter::default(),
    }
    .into()
}
