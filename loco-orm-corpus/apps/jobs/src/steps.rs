//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Job, Queue, Worker};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[("J08", |db| Box::pin(j08(db)))];

fn ts(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string()
}

fn now() -> NaiveDateTime {
    NaiveDateTime::parse_from_str("2026-03-01 12:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
}

/// J08 stale_workers: heartbeat older than NOW - 5 min, by name.
async fn j08(db: &Db) -> Value {
    let cutoff = now() - chrono::Duration::minutes(5);
    let rows = Worker::filter(Worker::last_heartbeat_at.lt(cutoff))
        .order_by(Worker::name)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|w| json!({"name": w.name, "last_heartbeat_at": ts(w.last_heartbeat_at)}))
            .collect(),
    )
}
