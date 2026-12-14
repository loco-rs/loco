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
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal);
    // BENCH_POOL_CHECK=off: test_before_acquire(false) (diagnostic variant only)
    let check = std::env::var("BENCH_POOL_CHECK").map(|v| v != "off").unwrap_or(true);
    Ok(SqlitePoolOptions::new()
        .max_connections(32)
        .test_before_acquire(check)
        .connect_with(opts)
        .await?)
}
