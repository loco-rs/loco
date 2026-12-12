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
