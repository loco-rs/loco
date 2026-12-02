pub mod dense;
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
