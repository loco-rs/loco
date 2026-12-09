//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Batch, Job, JobExecution, Queue, RecurringExecution, RecurringTask, Worker};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("J01", |db| Box::pin(j01(db))),
    ("J02", |db| Box::pin(j02(db))),
    ("J03", |db| Box::pin(j03(db))),
    ("J04", |db| Box::pin(j04(db))),
    ("J05", |db| Box::pin(j05(db))),
    ("J06", |db| Box::pin(j06(db))),
    ("J07", |db| Box::pin(j07(db))),
    ("J08", |db| Box::pin(j08(db))),
    ("J09", |db| Box::pin(j09(db))),
    ("J10", |db| Box::pin(j10(db))),
    ("J12", |db| Box::pin(j12(db))),
    ("J13", |db| Box::pin(j13(db))),
    ("J15", |db| Box::pin(j15(db))),
    ("J16", |db| Box::pin(j16(db))),
];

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

fn jid(j: &Job) -> i64 {
    *j.id.get()
}

/// J01 queue_overview: per-queue counts by status, zero counts included.
async fn j01(db: &Db) -> Value {
    let queues = Queue::all_ordered(db).await;
    let mut out = Vec::new();
    for q in queues {
        let qid = *q.id.get();
        let c = |st: &str| {
            let st = st.to_string();
            async move {
                Job::filter(Job::queue_id.eq(qid))
                    .filter(Job::status.eq(st))
                    .count(db)
                    .await
                    .unwrap()
            }
        };
        out.push(json!({"queue": q.name, "paused": q.paused, "ready": c("ready").await,
            "scheduled": c("scheduled").await, "claimed": c("claimed").await, "blocked": c("blocked").await}));
    }
    Value::Array(out)
}

impl Queue {
    async fn all_ordered(db: &Db) -> Vec<Queue> {
        let mut v = Queue::all(db).await.unwrap();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
}

/// J02 status_histogram: statuses with at least one job.
async fn j02(db: &Db) -> Value {
    let mut out = Vec::new();
    for st in [
        "blocked",
        "cancelled",
        "claimed",
        "discarded",
        "failed",
        "ready",
        "scheduled",
        "succeeded",
    ] {
        let n = Job::filter(Job::status.eq(st.to_string()))
            .count(db)
            .await
            .unwrap();
        if n > 0 {
            out.push(json!({"status": st, "count": n}));
        }
    }
    Value::Array(out)
}

/// J03 peek_next: next 20 ready-to-claim jobs in `default`, claim order.
async fn j03(db: &Db) -> Value {
    let q = Queue::filter(Queue::name.eq("default".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let rows = Job::filter(Job::queue_id.eq(*q.id.get()))
        .filter(Job::status.eq("ready".to_string()))
        .filter(Job::run_at.le(now()))
        .order_by((Job::priority, Job::run_at, Job::id))
        .limit(20)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|j| json!({"id": jid(j), "job_class": j.job_class, "priority": j.priority, "run_at": ts(j.run_at)}))
            .collect(),
    )
}

/// J04 queue_latency: per non-paused queue, seconds since the oldest due ready job.
async fn j04(db: &Db) -> Value {
    let mut out = Vec::new();
    for q in Queue::all_ordered(db)
        .await
        .into_iter()
        .filter(|q| !q.paused)
    {
        let first = Job::filter(Job::queue_id.eq(*q.id.get()))
            .filter(Job::status.eq("ready".to_string()))
            .filter(Job::run_at.le(now()))
            .order_by(Job::run_at)
            .first(db)
            .await
            .unwrap();
        if let Some(j) = first {
            out.push(json!({"queue": q.name, "latency_seconds": (now() - j.run_at).num_seconds()}));
        }
    }
    Value::Array(out)
}

/// J05 failed_page: page 3 of failed jobs, 25 per page.
async fn j05(db: &Db) -> Value {
    let total = Job::filter(Job::status.eq("failed".to_string()))
        .count(db)
        .await
        .unwrap();
    let rows = Job::filter(Job::status.eq("failed".to_string()))
        .order_by((Job::finished_at.desc(), Job::id.desc()))
        .limit(25)
        .offset(50)
        .all(db)
        .await
        .unwrap();
    let rows: Vec<Value> = rows
        .iter()
        .map(|j| {
            let head = j
                .last_error
                .as_ref()
                .map(|e| e.chars().take(200).collect::<String>());
            json!({"id": jid(j), "job_class": j.job_class, "attempts": j.attempts,
                "finished_at": j.finished_at.map(ts), "error_head": head})
        })
        .collect();
    json!({"total": total, "rows": rows})
}

/// J06 job_detail: anchor:retried-3 in mailers with its executions.
async fn j06(db: &Db) -> Value {
    let q = Queue::filter(Queue::name.eq("mailers".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let j = Job::filter(Job::queue_id.eq(*q.id.get()))
        .filter(Job::idempotency_key.eq("anchor:retried-3".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let ex = JobExecution::filter(JobExecution::job_id.eq(jid(&j)))
        .order_by(JobExecution::attempt)
        .all(db)
        .await
        .unwrap();
    json!({"id": jid(&j), "queue": q.name, "job_class": j.job_class, "status": j.status,
        "attempts": j.attempts, "result": j.result,
        "executions": ex.iter().map(|e| json!({"attempt": e.attempt, "worker_name": e.worker_name,
            "outcome": e.outcome, "error_class": e.error_class, "duration_ms": e.duration_ms})).collect::<Vec<_>>()})
}

/// J07 batch_progress_literal_prefix: labels starting with the literal `nightly_`.
async fn j07(db: &Db) -> Value {
    let rows = Batch::filter(Batch::label.starts_with("nightly_"))
        .order_by((Batch::label, Batch::id))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|b| {
                json!({"label": b.label, "total_jobs": b.total_jobs, "pending_jobs": b.pending_jobs,
                "failed_jobs": b.failed_jobs, "finished_at": b.finished_at.map(ts)})
            })
            .collect(),
    )
}

/// GAP(J09): no typed JSON-path predicate (args.tenant_id = 42 as a JSON number), so the
/// match runs client-side; counts as deferred(json-path-filter), not agree.
/// J09 jobs_for_tenant: ready/scheduled webhooks jobs whose args.tenant_id equals the JSON number 42.
async fn j09(db: &Db) -> Value {
    let q = Queue::filter(Queue::name.eq("webhooks".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let rows = Job::filter(Job::queue_id.eq(*q.id.get()))
        .order_by(Job::id)
        .all(db)
        .await
        .unwrap();
    let ids: Vec<i64> = rows
        .iter()
        .filter(|j| j.status == "ready" || j.status == "scheduled")
        .filter(|j| j.args.get("tenant_id").and_then(Value::as_f64) == Some(42.0))
        .map(jid)
        .collect();
    json!({"count": ids.len(), "ids": ids})
}

/// J10 class_failure_counts: failed jobs whose class starts with the literal `Billing::`.
async fn j10(db: &Db) -> Value {
    let rows = Job::filter(Job::status.eq("failed".to_string()))
        .filter(Job::job_class.starts_with("Billing::"))
        .order_by(Job::job_class)
        .group_by(Job::job_class)
        .select((Job::job_class, loco_orm::expr::count()))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(c, n)| json!({"job_class": c, "count": n}))
            .collect(),
    )
}

/// J12 chain_walk: follow parent_job_id from anchor:chain-50 to the root.
async fn j12(db: &Db) -> Value {
    let mut cur = Job::filter(Job::idempotency_key.eq("anchor:chain-50".to_string()))
        .first(db)
        .await
        .unwrap();
    let mut keys = Vec::new();
    while let Some(j) = cur {
        keys.push(j.idempotency_key.clone());
        cur = match j.parent_job_id {
            Some(p) => Job::filter(Job::id.eq(Id::new(p))).first(db).await.unwrap(),
            None => None,
        };
    }
    keys.reverse();
    json!(keys)
}

/// J13 worker_load: claimed jobs per worker name.
async fn j13(db: &Db) -> Value {
    let mut ws = Worker::all(db).await.unwrap();
    ws.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = Vec::new();
    for w in ws {
        let n = Job::filter(Job::status.eq("claimed".to_string()))
            .filter(Job::locked_by.eq(w.name.clone()))
            .count(db)
            .await
            .unwrap();
        out.push(json!({"name": w.name, "claimed": n}));
    }
    Value::Array(out)
}

/// J15 recurring_due_at_tick: enabled tasks with no execution at the tick (12:00).
async fn j15(db: &Db) -> Value {
    let mut tasks = RecurringTask::all(db).await.unwrap();
    tasks.sort_by(|a, b| a.task_key.cmp(&b.task_key));
    let mut out = Vec::new();
    for t in tasks.into_iter().filter(|t| t.enabled) {
        let n = RecurringExecution::filter(RecurringExecution::recurring_task_id.eq(*t.id.get()))
            .filter(RecurringExecution::scheduled_at.eq(now()))
            .count(db)
            .await
            .unwrap();
        if n == 0 {
            out.push(t.task_key);
        }
    }
    json!(out)
}

/// J16 orphan_locks: claimed jobs whose locked_by names no worker.
async fn j16(db: &Db) -> Value {
    let names: Vec<String> = Worker::all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    let rows = Job::filter(Job::status.eq("claimed".to_string()))
        .order_by(Job::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .filter(|j| !j.locked_by.as_ref().is_some_and(|n| names.contains(n)))
        .map(jid)
        .collect::<Vec<_>>())
}
