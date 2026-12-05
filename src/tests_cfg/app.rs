use crate::{
    app::{AppContext, SharedStore},
    cache,
    environment::Environment,
    storage::{self, Storage},
    tests_cfg::config::test_config,
};

pub async fn get_app_context() -> AppContext {
    let clock = crate::clock::Clock::system();
    // Always use in-memory cache for tests if feature is available, otherwise fall back to null
    #[cfg(feature = "cache_inmem")]
    let cache = cache::Cache::new(Box::new(
        // Use explicit capacity instead of default; expiry follows the context's clock.
        cache::drivers::inmem::Inmem::new(32 * 1024 * 1024).with_clock(clock.clone()),
    ));

    // If cache_inmem is not enabled, use null cache regardless of other features
    #[cfg(not(feature = "cache_inmem"))]
    let cache = cache::Cache::new(cache::drivers::null::new());

    AppContext {
        environment: Environment::Test,
        #[cfg(feature = "with-db")]
        db: super::db::dummy_connection().await,
        #[cfg(loco_orm_db)]
        db: loco_orm::Db::connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite"),
        queue_provider: None,
        config: test_config(),
        #[cfg(feature = "mailer")]
        mailer: None,
        storage: Storage::single(storage::drivers::mem::new()).into(),
        cache: cache.into(),
        shared_store: std::sync::Arc::new(SharedStore::default()),
        clock,
        routes: crate::controller::RouteTable::default(),
    }
}
