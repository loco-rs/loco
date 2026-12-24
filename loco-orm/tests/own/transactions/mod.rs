//! Commit, rollback, scope and routing behaviour that no ported Rails test covers. `SQLite`, and
//! PostgreSQL when `ORM_PG_URL` is set.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "../../w4_support/common.rs"]
mod common;

mod blocks;
mod connections;
mod pins;
mod routes;

use std::sync::{Arc, Mutex};

use loco_orm::{raw, ConnectOptions, Db, Dialect};

/// Whether this process runs only the current test, with `var` set to `value`. If not, such a process has run it: for
/// what a whole process shares.
fn alone(var: &str, value: &str) -> bool {
    if std::env::var(var).as_deref() == Ok(value) {
        return true;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([std::thread::current().name().unwrap(), "--exact"])
        .env(var, value)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success() && out.contains("1 passed"), "{out}");
    false
}

/// What happened, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, what: impl Into<String>) {
        self.0.lock().unwrap().push(what.into());
    }
    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    fn count(&self, start: &str) -> usize {
        self.all().iter().filter(|s| s.starts_with(start)).count()
    }
}

/// Every statement `db` sends from now on, transaction control included.
fn statements(db: &Db) -> Log {
    let log = Log::default();
    let to = log.clone();
    db.on_statement(move |event| to.push(event.sql().trim()));
    log
}

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn count(db: &Db, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    raw::query::<(i64,)>(&sql).one().on(db).await.unwrap().0
}

/// The connection options of each database under test; `name` is the PostgreSQL schema.
async fn targets(name: &str) -> Vec<ConnectOptions> {
    let mut out = vec![ConnectOptions::new("sqlite::memory:")];
    if let Some(db) = common::pg(name).await {
        db.close().await;
        let url = common::pg_server_url().unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        out.push(ConnectOptions::new(format!(
            "{url}{sep}options=-c%20search_path%3D{name}"
        )));
    }
    out
}

/// Each database, on a pool of one connection, with a table `rows_of (id, title)`.
async fn dbs(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(&db, &format!("CREATE TABLE rows_of (id {id}, title TEXT)")).await;
        out.push(db);
    }
    out
}

/// A SQLite file in a directory of its own, removed with it.
struct File(std::path::PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("loco-own-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn url(&self) -> String {
        format!("sqlite://{}?mode=rwc", self.0.join("a.db").display())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
