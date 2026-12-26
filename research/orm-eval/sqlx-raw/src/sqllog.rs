//! Captures every statement sqlx logs under the `sqlx::query` tracing target
//! (sqlx-core-0.9.1/src/logger.rs: QueryLogger::finish emits `summary` + `db.statement`).
use std::sync::Mutex;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

#[derive(Default)]
struct V {
    summary: String,
    statement: String,
}
impl Visit for V {
    fn record_str(&mut self, f: &Field, v: &str) {
        match f.name() {
            "summary" => self.summary = v.to_string(),
            "db.statement" => self.statement = v.to_string(),
            _ => {}
        }
    }
    fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
        if f.name() == "summary" {
            self.summary = format!("{v:?}");
        }
    }
}

impl<S: tracing::Subscriber> Layer<S> for Capture {
    fn on_event(&self, e: &tracing::Event<'_>, _: Context<'_, S>) {
        if e.metadata().target() != "sqlx::query" {
            return;
        }
        let mut v = V::default();
        e.record(&mut v);
        let sql = if v.statement.trim().is_empty() {
            v.summary
        } else {
            v.statement
        };
        let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ");
        LOG.lock().unwrap().push(sql);
    }
}

pub fn install() {
    tracing_subscriber::registry().with(Capture).init();
}

pub fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}
