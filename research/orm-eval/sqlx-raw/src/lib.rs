pub mod models;
pub mod scenario;
pub mod sqllog;

use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};

/// Fresh SQLite file DB with the pragmas the brief fixes for everyone.
pub async fn open_fresh(path: &str) -> anyhow::Result<SqlitePool> {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{path}{suffix}"));
    }
    let mut opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal);
    // BENCH_RAW_TUNED=1: the connection settings loco-orm applies (driver/sqlite.rs: row buffer 50,
    // Rails 8 pragmas) so the ratio is not a tuning difference (PERF-HUNT P4).
    if std::env::var_os("BENCH_RAW_TUNED").is_some() {
        opts = opts
            .foreign_keys(true)
            .row_buffer_size(50)
            .pragma("case_sensitive_like", "ON")
            .pragma("mmap_size", "134217728")
            .pragma("journal_size_limit", "67108864")
            .pragma("cache_size", "2000");
    }
    // BENCH_POOL_CHECK=off: test_before_acquire(false) (diagnostic variant only)
    let check = std::env::var("BENCH_POOL_CHECK").map(|v| v != "off").unwrap_or(true);
    Ok(SqlitePoolOptions::new()
        .max_connections(std::env::var("BENCH_POOL_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(32))
        .test_before_acquire(check)
        .connect_with(opts)
        .await?)
}
