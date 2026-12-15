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
    if std::env::var("BENCH_POOL_CHECK").is_ok_and(|v| v == "off") {
        opt.test_before_acquire(false);
    }
    let db = Database::connect(opt).await?;
    db.execute_unprepared("PRAGMA journal_mode=WAL;").await?;
    db.execute_unprepared("PRAGMA synchronous=NORMAL;").await?;
    Ok(db)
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
    if std::env::var("BENCH_POOL_CHECK").is_ok_and(|v| v == "off") {
        opt.test_before_acquire(false);
    }
    let db = Database::connect(opt).await?;
    if !pg {
        db.execute_unprepared("PRAGMA journal_mode=WAL;").await?;
        db.execute_unprepared("PRAGMA synchronous=NORMAL;").await?;
    }
    Ok(db)
}
