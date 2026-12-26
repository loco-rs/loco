//! What the areas of `own` share.
#![allow(dead_code, reason = "not every area uses all of it")]

#[allow(
    clippy::duplicate_mod,
    reason = "each area is mounted alone in the conformance crate"
)]
#[path = "../w4_support/common.rs"]
pub mod common;

use std::sync::{Arc, Mutex};

use loco_orm::{raw, ConnectOptions, Db};

/// Whether this process runs only the current test, with `var` set to `value`. If not, such a process has run it: for
/// what a whole process shares.
pub fn alone(var: &str, value: &str) -> bool {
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
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    pub fn push(&self, what: impl Into<String>) {
        self.0.lock().unwrap().push(what.into());
    }
    pub fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    pub fn count(&self, start: &str) -> usize {
        self.all().iter().filter(|s| s.starts_with(start)).count()
    }
}

/// Every statement `db` sends from now on, transaction control included.
pub fn statements(db: &Db) -> Log {
    let log = Log::default();
    let to = log.clone();
    db.on_statement(move |event| to.push(event.sql().trim()));
    log
}

pub async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

/// The connection options of each database under test; `name` is the PostgreSQL schema.
pub async fn targets(name: &str) -> Vec<ConnectOptions> {
    let mut out = Vec::new();
    if common::has_sqlite().await {
        out.push(ConnectOptions::new("sqlite::memory:"));
    }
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

/// A SQLite file in a directory of its own, removed with it.
pub struct File(pub std::path::PathBuf);

impl File {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("loco-own-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    pub fn url(&self) -> String {
        format!("sqlite://{}?mode=rwc", self.0.join("a.db").display())
    }
}

impl Drop for File {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
