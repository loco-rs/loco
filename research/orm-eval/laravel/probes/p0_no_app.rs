//! (a) What works without an `Application`: a `DatabaseManager` built by hand, its explicit
//! connection, and `db::table` on it. (b) A model query outside any application scope.
use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::DatabaseManager;
use laravel_bench::models::User;

#[tokio::main]
async fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/scenario.sqlite");
    let mut config = Database::default();
    config.default = "sqlite".into();
    config.connections.insert("sqlite".into(), ConnectionConfig::new(format!("sqlite://{path}")));
    let manager = DatabaseManager::new(&config, env!("CARGO_MANIFEST_DIR"));
    let conn = manager.connection("sqlite").expect("connection");
    let raw = conn.table("users").count().await;
    println!("(a) explicit connection, db::table count, no Application: {raw:?}");

    let r = std::panic::catch_unwind(|| User::query());
    println!("(b) building User::query() outside a scope: ok={}", r.is_ok());
    let n = tokio::spawn(async { User::query().count().await }).await;
    println!("(b) running it: {:?}", n.map_err(|e| e.to_string()));
}
