pub mod dense;
pub mod extra;
pub mod migration;
pub mod models;
pub mod scenario;

use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbErr};

/// Fresh SQLite file DB with the pragmas the brief mandates.
pub async fn connect(path: &str) -> Result<DatabaseConnection, DbErr> {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(format!("{path}-wal"));
    let _ = std::fs::remove_file(format!("{path}-shm"));
    let mut opt = ConnectOptions::new(format!("sqlite://{path}?mode=rwc"));
    opt.sqlx_logging(false);
    // BENCH_POOL_CHECK=off: test_before_acquire(false) (diagnostic variant only)
    if !std::env::var("BENCH_POOL_CHECK").is_ok_and(|v| v == "on") {
        opt.test_before_acquire(false);
    }
    opt.map_sqlx_sqlite_opts(|o| {
        o.foreign_keys(true)
            .row_buffer_size(50)
            .pragma("case_sensitive_like", "ON")
            .pragma("journal_mode", "WAL")
            .pragma("synchronous", "NORMAL")
            .pragma("mmap_size", "134217728")
            .pragma("journal_size_limit", "67108864")
            .pragma("cache_size", "2000")
    });
    Database::connect(opt).await
}

/// bench2: connect by `BENCH_BACKEND` (`sqlite` | `postgres`). Pool of 32 for every stack.
/// SQLite: `BENCH_SQLITE` file (WAL, synchronous=NORMAL); Postgres: `BENCH_PG_URL` (a fresh database).
pub async fn connect_backend() -> Result<DatabaseConnection, DbErr> {
    let mut opt;
    let pg = std::env::var("BENCH_BACKEND").is_ok_and(|v| v == "postgres");
    if pg {
        opt = ConnectOptions::new(std::env::var("BENCH_PG_URL").expect("BENCH_PG_URL"));
    } else {
        let path = std::env::var("BENCH_SQLITE").unwrap_or_else(|_| "data/bench.db".into());
        if let Some(d) = std::path::Path::new(&path).parent() {
            std::fs::create_dir_all(d).ok();
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{suffix}"));
        }
        opt = ConnectOptions::new(format!("sqlite://{path}?mode=rwc"));
    }
    opt.sqlx_logging(false).max_connections(std::env::var("BENCH_POOL_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(32));
    // Equal settings with raw sqlx (BENCH_POOL_CHECK=off, BENCH_RAW_TUNED=1) and loco-orm: no ping per
    // acquire on both backends; SQLite pragmas set per connection (the whole pool, not one connection).
    // BENCH_POOL_CHECK=on restores sqlx's default ping.
    if !std::env::var("BENCH_POOL_CHECK").is_ok_and(|v| v == "on") {
        opt.test_before_acquire(false);
    }
    if !pg {
        opt.map_sqlx_sqlite_opts(|o| {
            o.foreign_keys(true)
                .row_buffer_size(50)
                .pragma("case_sensitive_like", "ON")
                .pragma("journal_mode", "WAL")
                .pragma("synchronous", "NORMAL")
                .pragma("mmap_size", "134217728")
                .pragma("journal_size_limit", "67108864")
                .pragma("cache_size", "2000")
        });
    }
    Database::connect(opt).await
}
