//! Shared setup for the scenario, the benchmark and the probes.

pub mod models;
pub mod scenario;

use std::sync::Mutex;

use laravel::Application;
use laravel::config::Env;
use laravel::foundation::ApplicationBuilder;

/// Every SQL statement the listener saw since the last `take_sql`.
pub static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn take_sql() -> Vec<String> {
    std::mem::take(&mut *SQL.lock().unwrap())
}

/// The minimum the ORM needs: an `Application` with a database URL and the migrations.
/// `replace_env` keeps the process environment and `.env` out of it.
pub fn configure(db_path: &str, extra_url: &str) -> ApplicationBuilder {
    configure_quiet(db_path, extra_url)
        .booted(async |_| {
            laravel::db::listen(|query| {
                SQL.lock().unwrap().push(query.sql.clone());
                if std::env::var_os("BENCH_SQL_TO_STDERR").is_some() {
                    eprintln!("SQL\t{}", query.sql);
                }
            });
            Ok::<(), laravel::Error>(())
        })
}

/// The same without the SQL listener (the benchmark).
pub fn configure_quiet(db_path: &str, extra_url: &str) -> ApplicationBuilder {
    Application::configure()
        .replace_env(Env::from_iter([
            ("DB_CONNECTION", "sqlite".to_owned()),
            ("DATABASE_URL", format!("sqlite://{db_path}?mode=rwc{extra_url}")),
        ]))
        .with_migrations(laravel::db::migrations!("database/migrations"))
}

/// Backend-aware variant for bench2: `BENCH_BACKEND=postgres` takes `BENCH_PG_URL`, anything else the SQLite file.
/// `DB_MAX_CONNECTIONS` is Laravel's own pool-size variable; bench2 sets it to 32 for every stack.
pub fn configure_backend(db_path: &str, sqlite_extra_url: &str) -> ApplicationBuilder {
    if std::env::var("BENCH_BACKEND").as_deref() == Ok("postgres") {
        let url = std::env::var("BENCH_PG_URL").expect("BENCH_PG_URL");
        Application::configure()
            .replace_env(Env::from_iter([
                ("DB_CONNECTION", "postgres".to_owned()),
                ("DATABASE_URL", url),
                ("DB_MAX_CONNECTIONS", "32".to_owned()),
            ]))
            .with_migrations(laravel::db::migrations!("database/migrations"))
    } else {
        Application::configure()
            .replace_env(Env::from_iter([
                ("DB_CONNECTION", "sqlite".to_owned()),
                ("DATABASE_URL", format!("sqlite://{db_path}?mode=rwc{sqlite_extra_url}")),
                ("DB_MAX_CONNECTIONS", "32".to_owned()),
            ]))
            .with_migrations(laravel::db::migrations!("database/migrations"))
    }
}
