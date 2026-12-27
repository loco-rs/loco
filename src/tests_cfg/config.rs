use std::collections::HashMap;

use crate::{
    config::{self, Config},
    controller::middleware,
    logger, scheduler,
};

#[cfg(test)]
use tree_fs::{Tree, TreeBuilder};

#[must_use]
pub fn test_config() -> Config {
    Config {
        logger: config::Logger {
            spans: false,
            enable: false,
            pretty_backtrace: true,
            level: logger::LogLevel::Off,
            format: logger::Format::Json,
            override_filter: None,
            filter_parameters: None,
            file_appender: None,
        },
        server: config::Server {
            binding: "localhost".to_string(),
            port: 5555,
            host: "localhost".to_string(),
            ident: None,
            hosts: None,
            csp: None,
            timeouts: config::Timeouts::default(),
            max_connections: None,
            max_page_size: 100,
            middlewares: middleware::Config::default(),
        },
        #[cfg(loco_db)]
        database: get_database_config(),
        queue: None,
        auth: None,
        workers: config::Workers {
            mode: config::WorkerMode::ForegroundBlocking,
            max_concurrent_jobs: None,
        },
        mailer: None,
        notifications: None,
        webhooks: std::collections::BTreeMap::new(),
        initializers: None,
        settings: None,
        errors: config::Errors::default(),
        shutdown_timeout: 25_000,
        credentials: crate::credentials::Credentials::default(),
        sources: config::Sources::default(),
        development_secrets: config::DevelopmentSecrets::default(),
        scheduler: Some(scheduler::Config {
            jobs: HashMap::from([(
                "job 1".to_string(),
                scheduler::Job {
                    run: "echo loco".to_string(),
                    shell: true,
                    run_on_start: false,
                    cron: "*/5 * * * * *".to_string(),
                    tags: Some(vec!["base".to_string()]),
                    output: None,
                },
            )]),

            output: scheduler::Output::STDOUT,
        }),
        // Always use in-memory cache for tests if available
        cache: config::CacheConfig::InMem(config::InMemCacheConfig {
            max_capacity: 32 * 1024 * 1024, // Use explicit value instead of default
        }),
        storage: config::StorageConfig::Null,
    }
}

#[must_use]
pub fn get_database_config() -> config::Database {
    config::Database {
        strict_loading_by_default: false,
        query_log_tags: false,
        query_log_request_id: false,
        session_pooler: false,
        uri: "sqlite::memory:".to_string(),
        enable_logging: false,
        min_connections: 1,
        max_connections: 1,
        connect_timeout: 500,
        idle_timeout: 500,
        acquire_timeout: None,
        client_timeout: None,
        sqlite: crate::config::SqliteConfig::default(),
        auto_migrate: false,
        dangerously_truncate: false,
        dangerously_recreate: false,
        run_on_start: None,
        replica_uri: None,
    }
}

/// Creates a `SQLite` test database configuration with a temporary file
///
/// Returns both the database configuration and the [`tree_fs`] temporary folder
///
/// # Panics
///
/// Panics if the temporary folder cannot be created.
#[cfg(test)]
#[must_use]
pub fn get_sqlite_test_config(db_filename: &str) -> (config::Database, Tree) {
    let tree_fs = TreeBuilder::default()
        .drop(true)
        .create()
        .expect("create temp folder");

    let mut config = get_database_config();
    config.uri = format!(
        "sqlite://{}",
        tree_fs
            .root
            .join(format!("{db_filename}.db?mode=rwc"))
            .to_str()
            .unwrap()
    );

    (config, tree_fs)
}
