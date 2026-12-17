//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::JsonPath;
use loco_orm::prelude::*;
use loco_orm::{Dialect, Primary};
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
    ("J11", |db| Box::pin(j11(db))),
    ("J12", |db| Box::pin(j12(db))),
    ("J13", |db| Box::pin(j13(db))),
    ("J14", |db| Box::pin(j14(db))),
    ("J15", |db| Box::pin(j15(db))),
    ("J16", |db| Box::pin(j16(db))),
    ("J17", |db| Box::pin(j17(db))),
    ("J18", |db| Box::pin(j18(db))),
    ("J19", |db| Box::pin(j19(db))),
    ("J20", |db| Box::pin(j20(db))),
    ("J21", |db| Box::pin(j21(db))),
    ("J22", |db| Box::pin(j22(db))),
    ("J23", |db| Box::pin(j23(db))),
    ("J24", |db| Box::pin(j24(db))),
    ("J25", |db| Box::pin(j25(db))),
    ("J26", |db| Box::pin(j26(db))),
    ("J27", |db| Box::pin(j27(db))),
    ("J28", |db| Box::pin(j28(db))),
    ("J29", |db| Box::pin(j29(db))),
    ("J30", |db| Box::pin(j30(db))),
    ("J31", |db| Box::pin(j31(db))),
    ("J32", |db| Box::pin(j32(db))),
    ("J33", |db| Box::pin(j33(db))),
    ("J34", |db| Box::pin(j34(db))),
    ("J35", |db| Box::pin(j35(db))),
    ("J36", |db| Box::pin(j36(db))),
    ("J37", |db| Box::pin(j37(db))),
    ("J38", |db| Box::pin(j38(db))),
    ("J39", |db| Box::pin(j39(db))),
    ("J40", |db| Box::pin(j40(db))),
    ("J41", |db| Box::pin(j41(db))),
    ("J42", |db| Box::pin(j42(db))),
    ("J43", |db| Box::pin(j43(db))),
    ("J44", |db| Box::pin(j44(db))),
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
        .order(Worker::name)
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
        .order((Job::priority, Job::run_at, Job::id))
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
            .order(Job::run_at)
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
        .order((Job::finished_at.desc(), Job::id.desc()))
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
    let ex = JobExecution::filter(JobExecution::job_id.eq(j.id))
        .order(JobExecution::attempt)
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
        .order((Batch::label, Batch::id))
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

/// J09 jobs_for_tenant: ready/scheduled webhooks jobs whose args.tenant_id equals the JSON number 42
/// (typed `number_at`: the string "42" reads as NULL, 42.0 matches, D643).
async fn j09(db: &Db) -> Value {
    let q = Queue::filter(Queue::name.eq("webhooks".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let ids = Job::filter(Job::queue_id.eq(*q.id.get()))
        .filter(Job::status.in_list(["ready".to_string(), "scheduled".to_string()]))
        .filter(Job::args.number_at(&["tenant_id"]).eq(42.0))
        .order(Job::id)
        .select(Job::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i| *i.get())
        .collect::<Vec<i64>>();
    json!({"count": ids.len(), "ids": ids})
}

/// J10 class_failure_counts: failed jobs whose class starts with the literal `Billing::`.
async fn j10(db: &Db) -> Value {
    let rows = Job::filter(Job::status.eq("failed".to_string()))
        .filter(Job::job_class.starts_with("Billing::"))
        .order(Job::job_class)
        .group(Job::job_class)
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
            Some(p) => Job::filter(Job::id.eq(p)).first(db).await.unwrap(),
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
    let ticked = RecurringExecution::filter(RecurringExecution::scheduled_at.eq(now()))
        .select(RecurringExecution::recurring_task_id);
    let keys = RecurringTask::filter(RecurringTask::enabled.eq(true))
        .filter(RecurringTask::id.raw().not_in_query(ticked))
        .order(RecurringTask::task_key)
        .select(RecurringTask::task_key)
        .all(db)
        .await
        .unwrap();
    json!(keys)
}

/// J16 orphan_locks: claimed jobs whose locked_by names no worker (NULL counts as orphan).
async fn j16(db: &Db) -> Value {
    let names = Worker::query().select(Worker::name);
    let rows = Job::filter(Job::status.eq("claimed".to_string()))
        .filter(Cond::any_of([
            Job::locked_by.is_null(),
            Job::locked_by.not_in_query(names),
        ]))
        .order(Job::id)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(jid).collect::<Vec<_>>())
}

async fn qid<E: Primary>(db: &E, name: &str) -> i64 {
    *Queue::filter(Queue::name.eq(name.to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .id
        .get()
}

fn job_json(j: &Job) -> Value {
    json!({"id": jid(j), "status": j.status, "attempts": j.attempts, "max_attempts": j.max_attempts,
        "lock_version": j.lock_version, "created_at": ts(j.created_at.naive_utc())})
}

/// J11 ids_in_lists: empty, single and 70,000-element `IN` lists.
async fn j11(db: &Db) -> Value {
    let empty = Job::filter(Job::id.in_list(Vec::<Id<Job>>::new()))
        .order(Job::id)
        .all(db)
        .await
        .unwrap();
    let anchor = Job::filter(Job::idempotency_key.eq("anchor:ready-1".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let one = Job::filter(Job::id.in_list([anchor.id]))
        .order(Job::id)
        .all(db)
        .await
        .unwrap();
    let many = Job::filter(Job::id.in_list((1..=70_000i64).map(|k| Id::new(k * 3))))
        .all(db)
        .await
        .unwrap();
    json!({"empty": empty.iter().map(jid).collect::<Vec<_>>(),
        "one": one.iter().map(jid).collect::<Vec<_>>(),
        "many_count": many.len(), "many_sum": many.iter().map(jid).sum::<i64>()})
}

/// J14 execution_stats_24h: join executions to jobs, grouped by class.
async fn j14(db: &Db) -> Value {
    use loco_orm::expr::{count, sum};
    let q = qid(db, "default").await;
    let lo = now() - chrono::Duration::hours(24);
    let rows = JobExecution::query()
        .joins(JobExecution::job)
        .filter(Job::queue_id.eq(q))
        .filter(JobExecution::finished_at.ge(lo))
        .filter(JobExecution::finished_at.lt(now()))
        .order(Job::job_class)
        .group(Job::job_class)
        .select((
            Job::job_class,
            count(),
            count().filter(
                JobExecution::outcome.in_list(["error".to_string(), "timeout".to_string()]),
            ),
            sum(JobExecution::duration_ms),
        ))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(class, runs, errors, total)| {
                json!({"job_class": class, "runs": runs, "errors": errors,
                    "avg_ms": total.unwrap_or(0).div_euclid(runs)})
            })
            .collect(),
    )
}

async fn enqueue<E: Primary>(
    db: &E,
    queue: &str,
    class: &str,
    args: Value,
    run_at: NaiveDateTime,
    status: &str,
    key: Option<&str>,
) -> Job {
    Job::new()
        .set(Job::queue_id, qid(db, queue).await)
        .set(Job::job_class, class.to_string())
        .set(Job::args, args)
        .set(Job::priority, 0)
        .set(Job::status, status.to_string())
        .set(Job::run_at, run_at)
        .set(Job::attempts, 0)
        .set(Job::max_attempts, 25)
        .set(Job::idempotency_key, key.map(str::to_string))
        .create(db)
        .await
        .unwrap()
}

/// J17 enqueue.
async fn j17(db: &Db) -> Value {
    let j = enqueue(
        db,
        "default",
        "Mailer::WelcomeJob",
        json!({"user_id": 7}),
        now(),
        "ready",
        None,
    )
    .await;
    let q = qid(db, "default").await;
    let n = Job::filter(Job::queue_id.eq(q))
        .filter(Job::status.eq("ready".to_string()))
        .count(db)
        .await
        .unwrap();
    json!({"job": job_json(&j), "ready_in_default": n})
}

/// J18 enqueue_idempotent: check-then-insert.
async fn j18(db: &Db) -> Value {
    let q = qid(db, "default").await;
    let mut out = Vec::new();
    for key in ["anchor:ready-1", "fresh-key-1"] {
        let found = Job::filter(Job::queue_id.eq(q))
            .filter(Job::idempotency_key.eq(key.to_string()))
            .first(db)
            .await
            .unwrap();
        let (created, j) = match found {
            Some(j) => (false, j),
            None => (
                true,
                enqueue(
                    db,
                    "default",
                    "Mailer::WelcomeJob",
                    json!({}),
                    now(),
                    "ready",
                    Some(key),
                )
                .await,
            ),
        };
        out.push(json!({"key": key, "created": created, "status": j.status}));
    }
    Value::Array(out)
}

/// J19 enqueue_scheduled.
async fn j19(db: &Db) -> Value {
    let at = now() + chrono::Duration::hours(1);
    let j = enqueue(
        db,
        "reports",
        "Reports::DailyJob",
        json!({}),
        at,
        "scheduled",
        None,
    )
    .await;
    json!({"status": j.status, "run_at": ts(j.run_at)})
}

/// J20 bulk_enqueue_batch: one transaction, 5,000 rows by multi-row insert.
async fn j20(db: &Db) -> Value {
    let q = qid(db, "imports").await;
    db.transaction(async |tx| {
        let b = Batch::new()
            .set(Batch::label, "bulk-import-1".to_string())
            .set(Batch::total_jobs, 0)
            .set(Batch::pending_jobs, 0)
            .set(Batch::failed_jobs, 0)
            .set(Batch::on_finish_class, None::<String>)
            .set(Batch::finished_at, None::<NaiveDateTime>)
            .create(tx)
            .await?;
        let bid = *b.id.get();
        let rows = (1..=5000i64).map(|i| {
            Job::new()
                .set(Job::queue_id, q)
                .set(Job::job_class, "Imports::RowJob".to_string())
                .set(Job::args, json!({"row": i}))
                .set(Job::priority, (i % 3) as i16)
                .set(Job::status, "ready".to_string())
                .set(Job::run_at, now())
                .set(Job::attempts, 0)
                .set(Job::max_attempts, 25)
                .set(Job::batch_id, bid)
        });
        Job::insert_all(rows).run(tx).await?;
        b.change()
            .set(Batch::total_jobs, 5000)
            .set(Batch::pending_jobs, 5000)
            .set(Batch::failed_jobs, 0)
            .update(tx)
            .await?;
        Ok::<_, loco_orm::Error>(())
    })
    .await
    .unwrap();
    let b = Batch::filter(Batch::label.eq("bulk-import-1".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let by = Job::filter(Job::batch_id.eq(*b.id.get()))
        .order(Job::priority)
        .group(Job::priority)
        .select((Job::priority, loco_orm::expr::count()))
        .all(db)
        .await
        .unwrap();
    json!({"total_jobs": b.total_jobs, "pending_jobs": b.pending_jobs,
        "by_priority": by.into_iter().map(|(p, c)| json!({"priority": p, "count": c})).collect::<Vec<_>>()})
}

/// J21 bulk_enqueue_skip_duplicates: insert, ignoring unique conflicts.
async fn j21(db: &Db) -> Value {
    let q = qid(db, "imports").await;
    let rows = (51..=250i64).map(|k| {
        Job::new()
            .set(Job::queue_id, q)
            .set(Job::job_class, "Imports::RowJob".to_string())
            .set(Job::args, json!({"n": k}))
            .set(Job::priority, 0)
            .set(Job::status, "ready".to_string())
            .set(Job::run_at, now())
            .set(Job::attempts, 0)
            .set(Job::max_attempts, 25)
            .set(Job::idempotency_key, Some(format!("dup:{k}")))
    });
    let inserted = Job::insert_all(rows)
        .on_conflict_ignore()
        .run(db)
        .await
        .unwrap();
    let total = Job::filter(Job::queue_id.eq(q))
        .filter(Job::idempotency_key.starts_with("dup:"))
        .count(db)
        .await
        .unwrap();
    json!({"inserted": inserted, "skipped": 200 - inserted, "total_dup": total})
}

/// J22 promote_scheduled.
async fn j22(db: &Db) -> Value {
    let n = Job::filter(Job::status.eq("scheduled".to_string()))
        .filter(Job::run_at.le(now()))
        .change()
        .set(Job::status, "ready".to_string())
        .touch()
        .update_all(db)
        .await
        .unwrap();
    json!({"promoted": n})
}

/// J23 unblock_children: parent succeeded -> child ready at NOW.
async fn j23(db: &Db) -> Value {
    let done = Job::filter(Job::status.eq("succeeded".to_string())).select(Job::id);
    let blocked = Job::filter(Job::status.eq("blocked".to_string()))
        .filter(Job::parent_job_id.in_query(done));
    let ids: Vec<Job> = blocked.clone().all(db).await.unwrap();
    let n = blocked
        .change()
        .set(Job::status, "ready".to_string())
        .set(Job::run_at, now())
        .touch()
        .update_all(db)
        .await
        .unwrap();
    let mut keys: Vec<String> = ids
        .into_iter()
        .filter_map(|j| j.idempotency_key)
        .filter(|k| k.starts_with("anchor:"))
        .collect();
    keys.sort();
    json!({"count": n, "anchor_keys": keys})
}

// ---- worker-side transitions (J24-J37) --------------------------------------------------

fn ms(from: NaiveDateTime) -> i32 {
    (now() - from).num_milliseconds() as i32
}

async fn find_job<E: Primary>(db: &E, key: &str) -> Job {
    Job::filter(Job::idempotency_key.eq(key.to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

/// Claim up to `limit` ready jobs of unpaused `queues` for `worker`, in claim order, honouring
/// each queue's `max_concurrency` (the caller's transaction makes check and claim atomic on SQLite).
async fn claim<E: Primary>(
    db: &E,
    worker: &str,
    queues: &[&str],
    limit: usize,
) -> Vec<(Job, String)> {
    let mut qs = Vec::new();
    for n in queues {
        let q = Queue::filter(Queue::name.eq(n.to_string()))
            .first(db)
            .await
            .unwrap()
            .unwrap();
        if !q.paused {
            qs.push(q);
        }
    }
    let qids: Vec<i64> = qs.iter().map(|q| *q.id.get()).collect();
    let cands = Job::filter(Job::queue_id.in_list(qids))
        .filter(Job::status.eq("ready".to_string()))
        .filter(Job::run_at.le(now()))
        .order((Job::priority, Job::run_at, Job::id))
        .limit(if qs.iter().any(|q| q.max_concurrency.is_some()) {
            1000
        } else {
            limit as u64
        })
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for j in cands {
        if out.len() >= limit {
            break;
        }
        let q = qs.iter().find(|q| *q.id.get() == j.queue_id).unwrap();
        if let Some(max) = q.max_concurrency {
            let n = Job::filter(Job::queue_id.eq(j.queue_id))
                .filter(Job::status.eq("claimed".to_string()))
                .count(db)
                .await
                .unwrap();
            if n >= i64::from(max) {
                continue;
            }
        }
        let attempt = j.attempts + 1;
        // Another worker claimed it between our read and write (READ COMMITTED on PG;
        // SQLite serialises writers so this never fires there): skip it, as Ruby does.
        let j = match j
            .change()
            .set(Job::status, "claimed".to_string())
            .set(Job::locked_by, Some(worker.to_string()))
            .set(Job::locked_at, Some(now()))
            .set(Job::attempts, attempt)
            .update(db)
            .await
        {
            Ok(j) => j,
            Err(loco_orm::error::Error::Stale { .. }) => continue,
            Err(e) => panic!("claim: {e}"),
        };
        JobExecution::new()
            .set(JobExecution::job_id, j.id)
            .set(JobExecution::attempt, attempt)
            .set(JobExecution::worker_name, worker.to_string())
            .set(JobExecution::started_at, now())
            .set(JobExecution::outcome, "running".to_string())
            .create(db)
            .await
            .unwrap();
        out.push((j, q.name.clone()));
    }
    out
}

/// Terminal transition of a job with a batch (SPEC section 5): counters, finish, finalize job.
async fn terminal<E: Primary>(db: &E, batch_id: Option<i64>, status: &str) {
    let Some(bid) = batch_id else { return };
    let b = Batch::find(Id::new(bid), db).await.unwrap();
    let pending = b.pending_jobs - 1;
    let failed = b.failed_jobs + i32::from(status == "failed" || status == "discarded");
    let finished = if pending == 0 {
        Some(now())
    } else {
        b.finished_at
    };
    let class = b.on_finish_class.clone();
    b.change()
        .set(Batch::pending_jobs, pending)
        .set(Batch::failed_jobs, failed)
        .set(Batch::finished_at, finished)
        .update(db)
        .await
        .unwrap();
    if pending == 0
        && let Some(c) = class
    {
        enqueue(
            db,
            "default",
            &c,
            json!({"batch_id": bid}),
            now(),
            "ready",
            None,
        )
        .await;
    }
}

/// Finish the running execution of `job` with `outcome` (and error), return it.
async fn end_execution<E: Primary>(
    db: &E,
    job: &Job,
    outcome: &str,
    err: Option<(&str, &str)>,
    duration: Option<i32>,
) {
    let ex = JobExecution::filter(JobExecution::job_id.eq(job.id))
        .filter(JobExecution::outcome.eq("running".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let d = duration.unwrap_or_else(|| ms(ex.started_at));
    ex.change()
        .set(JobExecution::outcome, outcome.to_string())
        .set(JobExecution::finished_at, Some(now()))
        .set(JobExecution::duration_ms, Some(d))
        .set(JobExecution::error_class, err.map(|e| e.0.to_string()))
        .set(JobExecution::error_message, err.map(|e| e.1.to_string()))
        .update(db)
        .await
        .unwrap();
}

/// Complete a claimed job successfully.
async fn complete<E: Primary>(db: &E, key: &str) -> Job {
    let j = find_job(db, key).await;
    end_execution(db, &j, "ok", None, None).await;
    let batch = j.batch_id;
    let j = j
        .change()
        .set(Job::status, "succeeded".to_string())
        .set(Job::result, Some(json!({"ok": true})))
        .set(Job::finished_at, Some(now()))
        .set(Job::locked_by, None::<String>)
        .set(Job::locked_at, None::<NaiveDateTime>)
        .update(db)
        .await
        .unwrap();
    terminal(db, batch, "succeeded").await;
    j
}

/// J24 claim_one.
async fn j24(db: &Db) -> Value {
    let got = db
        .transaction(async |tx| {
            Ok::<_, loco_orm::Error>(claim(tx, "w-live-1", &["critical", "default"], 1).await)
        })
        .await
        .unwrap();
    let (j, q) = &got[0];
    json!({"id": jid(j), "queue": q, "attempts": j.attempts, "execution_attempt": j.attempts})
}

/// J25 claim_ten.
async fn j25(db: &Db) -> Value {
    let got = db
        .transaction(async |tx| {
            Ok::<_, loco_orm::Error>(claim(tx, "w-live-2", &["default"], 10).await)
        })
        .await
        .unwrap();
    json!(got.iter().map(|(j, _)| jid(j)).collect::<Vec<_>>())
}

/// J26 complete_batch_member (finalize_jobs via typed `number_at`, D643).
async fn j26(db: &Db) -> Value {
    let j = db
        .transaction(async |tx| Ok::<_, loco_orm::Error>(complete(tx, "anchor:claimed-live").await))
        .await
        .unwrap();
    let b = Batch::find(Id::new(j.batch_id.unwrap()), db).await.unwrap();
    let fin = Job::filter(Job::job_class.eq("Imports::FinalizeJob".to_string()))
        .filter(Job::args.number_at(&["batch_id"]).eq(*b.id.get() as f64))
        .count(db)
        .await
        .unwrap();
    json!({"status": j.status, "result": j.result,
        "batch": {"pending_jobs": b.pending_jobs, "failed_jobs": b.failed_jobs, "finished_at": b.finished_at.map(ts)},
        "finalize_jobs": fin})
}

/// A failed attempt: retry with backoff, or `failed` when exhausted.
async fn fail<E: Primary>(db: &E, key: &str, class: &str, msg: &str) -> Job {
    let j = find_job(db, key).await;
    end_execution(db, &j, "error", Some((class, msg)), None).await;
    let batch = j.batch_id;
    let last = format!("{class}: {msg}");
    let exhausted = j.attempts >= j.max_attempts;
    let n = i64::from(j.attempts);
    let ch = j
        .change()
        .set(Job::locked_by, None::<String>)
        .set(Job::locked_at, None::<NaiveDateTime>)
        .set(Job::last_error, Some(last));
    let j = if exhausted {
        ch.set(Job::status, "failed".to_string())
            .set(Job::finished_at, Some(now()))
            .update(db)
            .await
            .unwrap()
    } else {
        ch.set(Job::status, "scheduled".to_string())
            .set(
                Job::run_at,
                now() + chrono::Duration::seconds(n.pow(4) + 15),
            )
            .update(db)
            .await
            .unwrap()
    };
    if exhausted {
        terminal(db, batch, "failed").await;
    }
    j
}

/// J27 fail_with_retry.
async fn j27(db: &Db) -> Value {
    let j = db
        .transaction(async |tx| {
            Ok::<_, loco_orm::Error>(
                fail(
                    tx,
                    "anchor:claimed-retry",
                    "Net::ReadTimeout",
                    "timed out after 30s",
                )
                .await,
            )
        })
        .await
        .unwrap();
    json!({"status": j.status, "run_at": ts(j.run_at), "attempts": j.attempts, "last_error": j.last_error})
}

/// J28 fail_exhausted.
async fn j28(db: &Db) -> Value {
    let j = db
        .transaction(async |tx| {
            Ok::<_, loco_orm::Error>(fail(tx, "anchor:claimed-last", "RuntimeError", "boom").await)
        })
        .await
        .unwrap();
    json!({"status": j.status, "finished_at": j.finished_at.map(ts), "attempts": j.attempts})
}

/// J29 discard_old_failed.
async fn j29(db: &Db) -> Value {
    let q = qid(db, "webhooks").await;
    let n = Job::filter(Job::queue_id.eq(q))
        .filter(Job::status.eq("failed".to_string()))
        .filter(Job::finished_at.lt(now() - chrono::Duration::days(30)))
        .change()
        .set(Job::status, "discarded".to_string())
        .touch()
        .update_all(db)
        .await
        .unwrap();
    json!({"discarded": n})
}

/// J30 retry_failed.
async fn j30(db: &Db) -> Value {
    let j = find_job(db, "anchor:failed-1").await;
    let max = j.attempts + 1;
    let j = j
        .change()
        .set(Job::status, "ready".to_string())
        .set(Job::run_at, now())
        .set(Job::finished_at, None::<NaiveDateTime>)
        .set(Job::max_attempts, max)
        .update(db)
        .await
        .unwrap();
    json!({"status": j.status, "attempts": j.attempts, "max_attempts": j.max_attempts,
        "last_error": j.last_error, "lock_version": j.lock_version})
}

/// J31 cancel_optimistic: the second cancel holds a stale `lock_version`.
async fn j31(db: &Db) -> Value {
    let mut out = Vec::new();
    for (key, expect) in [("anchor:ready-1", 0), ("anchor:ready-2", 2)] {
        let j = find_job(db, key).await;
        let r = j
            .change()
            .set(Job::status, "cancelled".to_string())
            .set(Job::finished_at, Some(now()))
            .expect_lock_version(expect)
            .update(db)
            .await;
        out.push(match r {
            Ok(_) => json!({"key": key, "outcome": "cancelled"}),
            Err(e) => json!({"key": key, "outcome": {"error": e.label()}}),
        });
    }
    Value::Array(out)
}

/// J32 reap_dead_workers: one transaction per dead worker.
async fn j32(db: &Db) -> Value {
    let dead = Worker::filter(Worker::last_heartbeat_at.lt(now() - chrono::Duration::minutes(5)))
        .order(Worker::name)
        .all(db)
        .await
        .unwrap();
    let (mut released, mut failed, mut names) = (0, 0, Vec::new());
    for w in dead {
        let name = w.name.clone();
        let (r, f) = db
            .transaction(async |tx| {
                let held = Job::filter(Job::locked_by.eq(name.clone()))
                    .filter(Job::status.eq("claimed".to_string()))
                    .order(Job::id)
                    .all(tx)
                    .await?;
                let (mut r, mut f) = (0, 0);
                for j in held {
                    end_execution(tx, &j, "timeout", None, None).await;
                    let batch = j.batch_id;
                    let ch = j
                        .clone()
                        .change()
                        .set(Job::locked_by, None::<String>)
                        .set(Job::locked_at, None::<NaiveDateTime>);
                    if j.attempts >= j.max_attempts {
                        ch.set(Job::status, "failed".to_string())
                            .set(Job::finished_at, Some(now()))
                            .update(tx)
                            .await?;
                        terminal(tx, batch, "failed").await;
                        f += 1;
                    } else {
                        ch.set(Job::status, "ready".to_string())
                            .set(Job::run_at, now())
                            .update(tx)
                            .await?;
                        r += 1;
                    }
                }
                w.destroy(tx).await?;
                Ok::<_, loco_orm::Error>((r, f))
            })
            .await
            .unwrap();
        released += r;
        failed += f;
        names.push(name);
    }
    json!({"released": released, "failed": failed, "workers_deleted": names})
}

/// J33 prune_succeeded: chunks of 1,000 by ascending id, one transaction each.
async fn j33(db: &Db) -> Value {
    let cutoff = now() - chrono::Duration::days(90);
    let (mut deleted, mut chunks) = (0u64, 0u64);
    loop {
        let n = db
            .transaction(async |tx| {
                let ids = Job::filter(Job::status.eq("succeeded".to_string()))
                    .filter(Job::finished_at.lt(cutoff))
                    .filter(Job::batch_id.is_null())
                    .order(Job::id)
                    .limit(1000)
                    .select(Job::id)
                    .all(tx)
                    .await?;
                if ids.is_empty() {
                    return Ok::<_, loco_orm::Error>(0);
                }
                Job::filter(Job::id.in_list(ids)).delete_all(tx).await
            })
            .await
            .unwrap();
        if n == 0 {
            break;
        }
        deleted += n;
        chunks += 1;
    }
    let remaining = Job::filter(Job::status.eq("succeeded".to_string()))
        .count(db)
        .await
        .unwrap();
    json!({"deleted": deleted, "chunks": chunks, "remaining_succeeded": remaining})
}

/// J34 pause_blocks_claim.
async fn j34(db: &Db) -> Value {
    let q = Queue::filter(Queue::name.eq("low".to_string()))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let q = q
        .change()
        .set(Queue::paused, true)
        .update(db)
        .await
        .unwrap();
    let got = db
        .transaction(async |tx| Ok::<_, loco_orm::Error>(claim(tx, "w-live-2", &["low"], 1).await))
        .await
        .unwrap();
    json!({"paused": q.paused, "claimed": got.first().map(|(j, _)| jid(j))})
}

/// J35 recurring_enqueue: one transaction per due task.
async fn j35(db: &Db) -> Value {
    let mut out = Vec::new();
    for key in ["hourly-sync", "pulse-5m"] {
        let v = db
            .transaction(async |tx| {
                let t = RecurringTask::filter(RecurringTask::task_key.eq(key.to_string()))
                    .first(tx)
                    .await?
                    .unwrap();
                let ex = RecurringExecution::new()
                    .set(RecurringExecution::recurring_task_id, *t.id.get())
                    .set(RecurringExecution::scheduled_at, now())
                    .set(RecurringExecution::job_id, None::<i64>)
                    .create(tx)
                    .await?;
                let q = Queue::find(Id::new(t.queue_id), tx).await?;
                let j = Job::new()
                    .set(Job::queue_id, t.queue_id)
                    .set(Job::job_class, t.job_class.clone())
                    .set(Job::args, t.args.clone())
                    .set(Job::priority, 0)
                    .set(Job::status, "ready".to_string())
                    .set(Job::run_at, now())
                    .set(Job::attempts, 0)
                    .set(Job::max_attempts, 25)
                    .set(Job::idempotency_key, None::<String>)
                    .create(tx)
                    .await?;
                ex.change().set(RecurringExecution::job_id, Some(jid(&j))).update(tx).await?;
                t.clone().change().set(RecurringTask::last_enqueued_at, Some(now())).update(tx).await?;
                Ok::<_, loco_orm::Error>(json!({"key": key, "job_class": t.job_class, "queue": q.name, "run_at": ts(j.run_at)}))
            })
            .await
            .unwrap();
        out.push(v);
    }
    Value::Array(out)
}

/// J36 delete_queue_restrict.
async fn j36(db: &Db) -> Value {
    let mut out = Vec::new();
    for name in ["reports", "unused"] {
        let q = Queue::filter(Queue::name.eq(name.to_string()))
            .first(db)
            .await
            .unwrap()
            .unwrap();
        out.push(match q.destroy(db).await {
            Ok(()) => json!({"queue": name, "outcome": "deleted"}),
            Err(e) => json!({"queue": name, "outcome": {"error": e.label()}}),
        });
    }
    Value::Array(out)
}

/// J37 savepoint_completion_batch.
async fn j37(db: &Db) -> Value {
    // Own anchors: earlier steps (J25, J26) complete the seeded `anchor:claimed-*` jobs, so the
    // step claims three fresh jobs itself and does not depend on the run order.
    let keys = ["j37:dead-1", "j37:live", "j37:dead-2"];
    let batch = Batch::new()
        .set(Batch::label, "j37-batch".to_string())
        .set(Batch::total_jobs, 3)
        .set(Batch::pending_jobs, 3)
        .set(Batch::failed_jobs, 0)
        .set(Batch::on_finish_class, None::<String>)
        .set(Batch::finished_at, None::<NaiveDateTime>)
        .create(db)
        .await
        .unwrap();
    let qid_default = qid(db, "default").await;
    for key in keys {
        let j = Job::new()
            .set(Job::queue_id, qid_default)
            .set(Job::job_class, "Seed::ClaimedJob".to_string())
            .set(Job::args, json!({}))
            .set(Job::priority, 0)
            .set(Job::status, "claimed".to_string())
            .set(Job::run_at, now())
            .set(Job::attempts, 1)
            .set(Job::max_attempts, 25)
            .set(Job::locked_by, Some("w-j37".to_string()))
            .set(Job::locked_at, Some(now()))
            .set(Job::idempotency_key, Some(key.to_string()))
            .set(Job::batch_id, Some(*batch.id.get()))
            .create(db)
            .await
            .unwrap();
        JobExecution::new()
            .set(JobExecution::job_id, j.id)
            .set(JobExecution::attempt, 1)
            .set(JobExecution::worker_name, "w-j37".to_string())
            .set(JobExecution::started_at, now())
            .set(JobExecution::outcome, "running".to_string())
            .create(db)
            .await
            .unwrap();
    }
    let outcomes = db
        .transaction(async |tx| {
            let mut out = Vec::new();
            for key in keys {
                let r = tx
                    .transaction(async |sp| {
                        let j = complete(sp, key).await;
                        if key == "j37:live" {
                            JobExecution::new()
                                .set(JobExecution::job_id, j.id)
                                .set(JobExecution::attempt, j.attempts)
                                .set(JobExecution::worker_name, "dup".to_string())
                                .set(JobExecution::started_at, now())
                                .set(JobExecution::outcome, "ok".to_string())
                                .create(sp)
                                .await?;
                        }
                        Ok::<_, loco_orm::Error>(())
                    })
                    .await;
                out.push(match r {
                    Ok(()) => json!("completed"),
                    Err(e) => json!({"error": e.label()}),
                });
            }
            Ok::<_, loco_orm::Error>(out)
        })
        .await
        .unwrap();
    let mut res = Vec::new();
    for (key, o) in keys.iter().zip(outcomes) {
        res.push(json!({"key": key, "outcome": o, "status": find_job(db, key).await.status}));
    }
    Value::Array(res)
}

// ---- concurrency (J38-J43) ---------------------------------------------------------------
// SQLite has no SKIP LOCKED: writers serialize on `BEGIN IMMEDIATE` plus the busy timeout (SPEC [D]).
// Every task uses one fixed worker name so the table dump does not depend on scheduling.

async fn drain(db: &Db, tasks: usize, per_tx: usize) -> Value {
    // One queue per call: a full run executes J38 and J39 on the same database.
    let qname = format!("drain-{tasks}");
    let q = Queue::new()
        .set(Queue::name, qname.clone())
        .set(Queue::paused, false)
        .set(Queue::max_concurrency, None::<i32>)
        .create(db)
        .await
        .unwrap();
    Job::insert_all((1..=2000).map(|i| {
        Job::new()
            .set(Job::queue_id, *q.id.get())
            .set(Job::job_class, "Drain::Job".to_string())
            .set(Job::args, json!({"n": i}))
            .set(Job::priority, 0)
            .set(Job::status, "ready".to_string())
            .set(Job::run_at, now())
            .set(Job::attempts, 0)
            .set(Job::max_attempts, 25)
            .set(Job::idempotency_key, None::<String>)
    }))
    .run(db)
    .await
    .unwrap();
    let workers = (0..tasks).map(|_| async {
        loop {
            // D1359: concurrent drainers can meet a SQLite busy/locked error under host load;
            // the transaction rolled back whole, so running it again is the Rails retry.
            let mut attempts = 0;
            let n = loop {
                let outcome = db
                    .transaction(async |tx| {
                        let got = claim(tx, "w-drain", &[qname.as_str()], per_tx).await;
                        for (j, _) in &got {
                            end_execution(tx, j, "ok", None, Some(0)).await;
                            j.clone()
                                .change()
                                .set(Job::status, "succeeded".to_string())
                                .set(Job::finished_at, Some(now()))
                                .set(Job::locked_by, None::<String>)
                                .set(Job::locked_at, None::<NaiveDateTime>)
                                .update(tx)
                                .await?;
                        }
                        Ok::<_, loco_orm::Error>(got.len())
                    })
                    .await;
                match outcome {
                    Ok(n) => break n,
                    Err(_) if attempts < 50 => {
                        attempts += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                    }
                    Err(e) => panic!("drain: {e:?}"),
                }
            };
            if n == 0 {
                break;
            }
        }
    });
    futures::future::join_all(workers).await;
    let qid = *q.id.get();
    let succeeded = Job::filter(Job::queue_id.eq(qid))
        .filter(Job::status.eq("succeeded".to_string()))
        .count(db)
        .await
        .unwrap();
    let still_ready = Job::filter(Job::queue_id.eq(qid))
        .filter(Job::status.eq("ready".to_string()))
        .count(db)
        .await
        .unwrap();
    let ids = Job::filter(Job::queue_id.eq(qid))
        .select(Job::id)
        .all(db)
        .await
        .unwrap();
    let execs = JobExecution::filter(JobExecution::job_id.in_list(ids))
        .all(db)
        .await
        .unwrap();
    let mut per = std::collections::HashMap::new();
    for e in &execs {
        *per.entry(e.job_id).or_insert(0i64) += 1;
    }
    json!({"succeeded": succeeded, "executions": execs.len(),
        "max_executions_per_job": per.values().max().copied().unwrap_or(0), "still_ready": still_ready})
}

/// J38 drain_8_workers.
async fn j38(db: &Db) -> Value {
    drain(db, 8, 1).await
}

/// J39 drain_32_workers_batched.
async fn j39(db: &Db) -> Value {
    drain(db, 32, 5).await
}

/// J40 concurrency_limit_race: 8 tasks, limit 2 on `critical`.
async fn j40(db: &Db) -> Value {
    let tasks = (0..8).map(|_| async {
        db.transaction(async |tx| {
            Ok::<_, loco_orm::Error>(claim(tx, "w-race", &["critical"], 1).await.len())
        })
        .await
        .unwrap()
    });
    futures::future::join_all(tasks).await;
    let q = qid(db, "critical").await;
    let claimed = Job::filter(Job::queue_id.eq(q))
        .filter(Job::status.eq("claimed".to_string()))
        .count(db)
        .await
        .unwrap();
    let ready = Job::filter(Job::queue_id.eq(q))
        .filter(Job::status.eq("ready".to_string()))
        .count(db)
        .await
        .unwrap();
    json!({"claimed": claimed, "ready": ready})
}

/// J41 recurring_two_schedulers: both race to enqueue tick 13:00.
async fn j41(db: &Db) -> Value {
    let tick = now() + chrono::Duration::hours(1);
    let tasks = (0..2).map(|_| async {
        db.transaction(async |tx| {
            let t = RecurringTask::filter(RecurringTask::task_key.eq("hourly-sync".to_string()))
                .first(tx)
                .await?
                .unwrap();
            let seen =
                RecurringExecution::filter(RecurringExecution::recurring_task_id.eq(*t.id.get()))
                    .filter(RecurringExecution::scheduled_at.eq(tick))
                    .exists(tx)
                    .await?;
            if seen {
                return Ok::<_, loco_orm::Error>("duplicate");
            }
            let ex = RecurringExecution::new()
                .set(RecurringExecution::recurring_task_id, *t.id.get())
                .set(RecurringExecution::scheduled_at, tick)
                .set(RecurringExecution::job_id, None::<i64>)
                .create(tx)
                .await?;
            let j = enqueue(
                tx,
                "default",
                &t.job_class,
                t.args.clone(),
                tick,
                "ready",
                None,
            )
            .await;
            ex.change()
                .set(RecurringExecution::job_id, Some(jid(&j)))
                .update(tx)
                .await?;
            Ok("created")
        })
        .await
        .unwrap_or_else(|e| {
            assert_eq!(e.label(), "unique_violation");
            "duplicate"
        })
    });
    let mut outcomes = futures::future::join_all(tasks).await;
    outcomes.sort_unstable();
    let executions = RecurringExecution::filter(RecurringExecution::scheduled_at.eq(tick))
        .count(db)
        .await
        .unwrap();
    let jobs = Job::filter(Job::job_class.eq("SyncJob".to_string()))
        .filter(Job::run_at.eq(tick))
        .count(db)
        .await
        .unwrap();
    json!({"outcomes": outcomes, "executions": executions, "jobs": jobs})
}

/// J42 idempotency_race: 8 tasks enqueue key `race:1`.
async fn j42(db: &Db) -> Value {
    let tasks = (0..8).map(|_| async {
        db.transaction(async |tx| {
            let seen = Job::filter(Job::idempotency_key.eq("race:1".to_string()))
                .exists(tx)
                .await?;
            if seen {
                return Ok::<_, loco_orm::Error>("existing");
            }
            // `?`, not the unwrapping `enqueue` helper: the losing racers see a unique violation.
            Job::new()
                .set(Job::queue_id, qid(tx, "default").await)
                .set(Job::job_class, "Race::Job".to_string())
                .set(Job::args, json!({}))
                .set(Job::priority, 0)
                .set(Job::status, "ready".to_string())
                .set(Job::run_at, now())
                .set(Job::attempts, 0)
                .set(Job::max_attempts, 25)
                .set(Job::idempotency_key, Some("race:1".to_string()))
                .create(tx)
                .await?;
            Ok("created")
        })
        .await
        .unwrap_or_else(|e| {
            assert_eq!(e.label(), "unique_violation");
            "existing"
        })
    });
    let mut outcomes = futures::future::join_all(tasks).await;
    outcomes.sort_unstable();
    let rows = Job::filter(Job::idempotency_key.eq("race:1".to_string()))
        .count(db)
        .await
        .unwrap();
    json!({"outcomes": outcomes, "rows": rows})
}

/// J43 crash_mid_claim. SQLite: the network cut is n/a (SPEC [D]); the transaction is abandoned
/// (rolled back) after the claim, then a second read sees the untouched job.
async fn j43(db: &Db) -> Value {
    let r = db
        .transaction(async |tx| {
            let j = find_job(tx, "anchor:ready-1").await;
            let attempt = j.attempts + 1;
            let j = j
                .change()
                .set(Job::status, "claimed".to_string())
                .set(Job::locked_by, Some("w-crash".to_string()))
                .set(Job::locked_at, Some(now()))
                .set(Job::attempts, attempt)
                .update(tx)
                .await?;
            JobExecution::new()
                .set(JobExecution::job_id, j.id)
                .set(JobExecution::attempt, attempt)
                .set(JobExecution::worker_name, "w-crash".to_string())
                .set(JobExecution::started_at, now())
                .set(JobExecution::outcome, "running".to_string())
                .create(tx)
                .await?;
            Err::<(), _>(loco_orm::Error::RolledBack)
        })
        .await;
    assert!(r.is_err());
    let j = find_job(db, "anchor:ready-1").await;
    let executions = JobExecution::filter(JobExecution::job_id.eq(j.id))
        .count(db)
        .await
        .unwrap();
    let pool_ok = Queue::filter(Queue::name.eq("default".to_string()))
        .exists(db)
        .await
        .unwrap();
    json!({"status": j.status, "attempts": j.attempts, "executions": executions, "pool_ok": pool_ok})
}

/// J44 lock_timeout_vs_skip (PG only, SPEC [D]: n/a on SQLite). A holds `FOR UPDATE` on
/// `anchor:ready-1`; B (200 ms lock timeout) fails a plain update on it, then claims the first
/// other ready `default` job with `FOR UPDATE SKIP LOCKED`.
async fn j44(db: &Db) -> Value {
    if db.dialect() != Dialect::Postgres {
        return json!({"n_a": "sqlite"});
    }
    let (locked_tx, locked_rx) = tokio::sync::oneshot::channel::<()>();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    let a = async {
        let r = db
            .transaction(async |tx| {
                Job::filter(Job::idempotency_key.eq("anchor:ready-1".to_string()))
                    .lock()
                    .first(tx)
                    .await?;
                locked_tx.send(()).ok();
                done_rx.await.ok();
                Err::<(), _>(loco_orm::Error::RolledBack)
            })
            .await;
        assert!(r.is_err());
    };
    let b = async {
        locked_rx.await.unwrap();
        let b_update = db
            .transaction_with(
                TxOptions::new().lock_timeout(std::time::Duration::from_millis(200)),
                async |tx| {
                    let j = find_job(tx, "anchor:ready-1").await;
                    j.change().set(Job::priority, 5).update(tx).await?;
                    Ok::<_, loco_orm::Error>(())
                },
            )
            .await;
        let b_update = match b_update {
            Ok(()) => json!({"error": null}),
            Err(e) => json!({"error": e.label()}),
        };
        let anchor = find_job(db, "anchor:ready-1").await;
        let claimed = db
            .transaction(async |tx| {
                let q = Queue::filter(Queue::name.eq("default".to_string()))
                    .first(tx)
                    .await?
                    .unwrap();
                let j = Job::filter(Job::queue_id.eq(*q.id.get()))
                    .filter(Job::status.eq("ready".to_string()))
                    .filter(Job::run_at.le(now()))
                    .order((Job::priority, Job::run_at, Job::id))
                    .limit(1)
                    .lock()
                    .skip_locked()
                    .first(tx)
                    .await?
                    .unwrap();
                let attempt = j.attempts + 1;
                let j = j
                    .change()
                    .set(Job::status, "claimed".to_string())
                    .set(Job::locked_by, Some("w-skip".to_string()))
                    .set(Job::locked_at, Some(now()))
                    .set(Job::attempts, attempt)
                    .update(tx)
                    .await?;
                JobExecution::new()
                    .set(JobExecution::job_id, j.id)
                    .set(JobExecution::attempt, attempt)
                    .set(JobExecution::worker_name, "w-skip".to_string())
                    .set(JobExecution::started_at, now())
                    .set(JobExecution::outcome, "running".to_string())
                    .create(tx)
                    .await?;
                Ok::<_, loco_orm::Error>(jid(&j) != jid(&anchor))
            })
            .await
            .unwrap();
        done_tx.send(()).ok();
        json!({"b_update": b_update, "b_skip_claimed_other": claimed})
    };
    let ((), v) = futures::future::join(a, b).await;
    v
}
