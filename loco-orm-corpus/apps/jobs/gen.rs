//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale)`.
//! Anchors of SPEC 5.1 first, then generated rows (SPEC 5.2, scale 1 sizes). Timestamps are
//! written as `YYYY-MM-DD HH:MM:SS.ffffff` (the text form ActiveRecord reads).

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";
const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

/// `NOW + off` seconds, formatted for SQLite.
pub fn ts(off: i64) -> String {
    let dt = chrono::DateTime::from_timestamp(NOW_SECS + off, 0).unwrap();
    dt.format("%Y-%m-%d %H:%M:%S.000000").to_string()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const QUEUES: &[(i64, &str, bool, Option<i32>)] = &[
    (1, "default", false, None),
    (2, "mailers", false, None),
    (3, "critical", false, Some(2)),
    (4, "low", false, None),
    (5, "webhooks", false, None),
    (6, "reports", false, None),
    (7, "imports", false, None),
    (8, "maintenance", true, None),
    (9, "unused", false, None),
];

struct J {
    queue: i64,
    class: &'static str,
    args: String,
    priority: i16,
    status: &'static str,
    run_at: String,
    attempts: i32,
    max_attempts: i32,
    locked_by: Option<&'static str>,
    locked_at: Option<String>,
    finished_at: Option<String>,
    last_error: Option<String>,
    result: Option<String>,
    key: Option<String>,
    batch: Option<i64>,
    parent: Option<i64>,
    lock_version: i32,
    created_at: String,
}

fn job(queue: i64, key: &str, status: &'static str) -> J {
    J {
        queue,
        class: "Anchor::Job",
        args: format!("{{\"anchor\":\"{key}\"}}"),
        priority: 0,
        status,
        run_at: ts(-3600),
        attempts: 0,
        max_attempts: 25,
        locked_by: None,
        locked_at: None,
        finished_at: None,
        last_error: None,
        result: None,
        key: Some(key.to_string()),
        batch: None,
        parent: None,
        lock_version: 0,
        created_at: ts(-86400),
    }
}

/// An execution row: (job id, attempt, worker, started, finished, outcome, class, message, ms).
type Ex = (
    i64,
    i32,
    &'static str,
    String,
    Option<String>,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<i32>,
);

pub struct Seeder {
    c: SqliteConnection,
    next_job: i64,
    execs: Vec<Ex>,
}

impl Seeder {
    async fn insert(&mut self, j: J) -> Result<i64, sqlx::Error> {
        let id = self.next_job;
        self.next_job += 1;
        sqlx::query("INSERT INTO jobs (id, queue_id, job_class, args, result, priority, status, run_at, attempts, max_attempts, locked_by, locked_at, finished_at, last_error, idempotency_key, concurrency_key, batch_id, parent_job_id, legacy_queue_name, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,NULL,?,?,NULL,?,?,?)")
            .bind(id).bind(j.queue).bind(j.class).bind(&j.args).bind(&j.result).bind(j.priority)
            .bind(j.status).bind(&j.run_at).bind(j.attempts).bind(j.max_attempts).bind(j.locked_by)
            .bind(&j.locked_at).bind(&j.finished_at).bind(&j.last_error).bind(&j.key)
            .bind(j.batch).bind(j.parent).bind(j.lock_version).bind(&j.created_at).bind(&j.created_at)
            .execute(&mut self.c).await?;
        Ok(id)
    }

    async fn flush_execs(&mut self) -> Result<(), sqlx::Error> {
        let mut id = 1;
        for (job, attempt, worker, started, fin, outcome, class, msg, ms) in
            std::mem::take(&mut self.execs)
        {
            sqlx::query("INSERT INTO job_executions (id, job_id, attempt, worker_name, started_at, finished_at, outcome, error_class, error_message, duration_ms) VALUES (?,?,?,?,?,?,?,?,?,?)")
                .bind(id).bind(job).bind(attempt).bind(worker).bind(started).bind(fin).bind(outcome)
                .bind(class).bind(msg).bind(ms).execute(&mut self.c).await?;
            id += 1;
        }
        Ok(())
    }

    /// Executions 1..n-1 `error`, the n-th `running`.
    fn running_history(&mut self, id: i64, attempts: i32, worker: &'static str, started: i64) {
        for a in 1..attempts {
            self.execs.push((
                id,
                a,
                worker,
                ts(started - 600 * (attempts - a) as i64),
                Some(ts(started - 600 * (attempts - a) as i64 + 5)),
                "error",
                Some("Net::ReadTimeout"),
                Some("execution expired"),
                Some(5000),
            ));
        }
        self.execs.push((
            id,
            attempts,
            worker,
            ts(started),
            None,
            "running",
            None,
            None,
            None,
        ));
    }
}

/// Seed `url` (a `sqlite:` URL whose schema Loco's migrations already created).
pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    for (id, name, paused, max) in QUEUES {
        sqlx::query("INSERT INTO queues (id, name, paused, max_concurrency, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(name).bind(paused).bind(max).bind(NOW).bind(NOW).execute(&mut c).await?;
    }
    // Workers (SPEC 5.1).
    for (i, (name, queues, hb)) in [
        ("w-live-1", "critical,default", -10),
        ("w-live-2", "default,low", -20),
        ("w-dead", "default", -1800),
    ]
    .iter()
    .enumerate()
    {
        sqlx::query("INSERT INTO workers (id, name, hostname, pid, queues, started_at, last_heartbeat_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(name).bind("host-a").bind(1000 + i as i64).bind(queues)
            .bind(ts(-86400)).bind(ts(*hb)).execute(&mut c).await?;
    }
    // Batches: anchor-batch (1), nightly ones (2..4).
    for (id, label, total, pending, failed, class, fin) in [
        (
            1_i64,
            "anchor-batch",
            10,
            1,
            1,
            Some("Imports::FinalizeJob"),
            None,
        ),
        (2, "nightly_2026-02-27", 3, 0, 0, None, Some(ts(-172800))),
        (3, "nightly_2026-02-28", 3, 0, 0, None, Some(ts(-86400))),
        (4, "nightlyX2026-02-28", 3, 1, 0, None, None),
    ] {
        sqlx::query("INSERT INTO batches (id, label, total_jobs, pending_jobs, failed_jobs, on_finish_class, finished_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(label).bind(total).bind(pending).bind(failed).bind(class).bind(fin).bind(NOW).bind(NOW)
            .execute(&mut c).await?;
    }
    let mut s = Seeder {
        c,
        next_job: 1,
        execs: Vec::new(),
    };

    // ready-1, ready-2
    let mut j = job(1, "anchor:ready-1", "ready");
    j.run_at = ts(-3600);
    s.insert(j).await?;
    let mut j = job(1, "anchor:ready-2", "ready");
    j.run_at = ts(-7200);
    j.lock_version = 3;
    s.insert(j).await?;
    // claimed-live (batch 1)
    let mut j = job(1, "anchor:claimed-live", "claimed");
    j.attempts = 1;
    j.locked_by = Some("w-live-1");
    j.locked_at = Some(ts(-40));
    j.batch = Some(1);
    let id = s.insert(j).await?;
    s.running_history(id, 1, "w-live-1", -40);
    // claimed-retry
    let mut j = job(1, "anchor:claimed-retry", "claimed");
    j.attempts = 3;
    j.locked_by = Some("w-live-2");
    j.locked_at = Some(ts(-5));
    let id = s.insert(j).await?;
    s.running_history(id, 3, "w-live-2", -5);
    // claimed-last
    let mut j = job(1, "anchor:claimed-last", "claimed");
    j.attempts = 5;
    j.max_attempts = 5;
    j.locked_by = Some("w-live-2");
    j.locked_at = Some(ts(-5));
    let id = s.insert(j).await?;
    s.running_history(id, 5, "w-live-2", -5);
    // claimed-dead-1/2
    for (k, n) in [("anchor:claimed-dead-1", 1), ("anchor:claimed-dead-2", 2)] {
        let mut j = job(1, k, "claimed");
        j.attempts = n;
        j.locked_by = Some("w-dead");
        j.locked_at = Some(ts(-1860));
        let id = s.insert(j).await?;
        s.running_history(id, n, "w-dead", -1860);
    }
    // retried-3 (mailers)
    let mut j = job(2, "anchor:retried-3", "succeeded");
    j.attempts = 3;
    j.finished_at = Some(ts(-86400));
    j.result = Some("{\"delivered\":true}".into());
    let id = s.insert(j).await?;
    for a in 1..=3 {
        let (o, c_, m): (&str, Option<&str>, Option<&str>) = if a < 3 {
            ("error", Some("Net::SMTPError"), Some("450 try later"))
        } else {
            ("ok", None, None)
        };
        let st = -86400 - 600 * (4 - a as i64);
        s.execs.push((
            id,
            a,
            "w-live-1",
            ts(st),
            Some(ts(st + 2)),
            o,
            c_,
            m,
            Some(2000),
        ));
    }
    // failed-1 (webhooks)
    let mut j = job(5, "anchor:failed-1", "failed");
    j.attempts = 25;
    j.finished_at = Some(ts(-172800));
    j.last_error = Some("Net::ReadTimeout: execution expired".into());
    let id = s.insert(j).await?;
    for a in 1..=25 {
        let st = -172800 - 600 * (26 - a as i64);
        s.execs.push((
            id,
            a,
            "w-live-1",
            ts(st),
            Some(ts(st + 5)),
            "error",
            Some("Net::ReadTimeout"),
            Some("execution expired"),
            Some(5000),
        ));
    }
    // null-result
    let mut j = job(2, "anchor:null-result", "succeeded");
    j.attempts = 1;
    j.finished_at = Some(ts(-3600));
    j.result = Some("null".into());
    let id = s.insert(j).await?;
    s.execs.push((
        id,
        1,
        "w-live-1",
        ts(-3610),
        Some(ts(-3600)),
        "ok",
        None,
        None,
        Some(10000),
    ));
    // chain 1..50 (low)
    let mut prev = None;
    for k in 1..=50 {
        let mut j = job(
            4,
            &format!("anchor:chain-{k}"),
            if k <= 11 { "succeeded" } else { "blocked" },
        );
        j.parent = prev;
        if k <= 11 {
            j.attempts = 1;
            j.finished_at = Some(ts(-3000 + k * 60));
            j.result = Some("{}".into());
        }
        let id = s.insert(j).await?;
        if k <= 11 {
            s.execs.push((
                id,
                1,
                "w-live-2",
                ts(-3010 + k * 60),
                Some(ts(-3000 + k * 60)),
                "ok",
                None,
                None,
                Some(10000),
            ));
        }
        prev = Some(id);
    }
    // dup:1..100 (imports)
    for k in 1..=100 {
        s.insert(job(7, &format!("dup:{k}"), "ready")).await?;
    }
    // anchor-batch members
    for k in 1..=8 {
        let mut j = job(7, &format!("anchor:batch-ok-{k}"), "succeeded");
        j.attempts = 1;
        j.finished_at = Some(ts(-7200));
        j.result = Some("{}".into());
        j.batch = Some(1);
        let id = s.insert(j).await?;
        s.execs.push((
            id,
            1,
            "w-live-1",
            ts(-7210),
            Some(ts(-7200)),
            "ok",
            None,
            None,
            Some(10000),
        ));
    }
    let mut j = job(7, "anchor:batch-failed", "failed");
    j.attempts = 1;
    j.max_attempts = 1;
    j.finished_at = Some(ts(-7200));
    j.last_error = Some("RuntimeError: boom".into());
    j.batch = Some(1);
    let id = s.insert(j).await?;
    s.execs.push((
        id,
        1,
        "w-live-1",
        ts(-7210),
        Some(ts(-7200)),
        "error",
        Some("RuntimeError"),
        Some("boom"),
        Some(10000),
    ));
    // nightly batches: 3 jobs each, all terminal except one in batch 4
    for (b, pending) in [(2_i64, 0), (3, 0), (4, 1)] {
        for k in 0..3 {
            let open = k < pending;
            let mut j = job(
                6,
                &format!("anchor:nightly-{b}-{k}"),
                if open { "ready" } else { "succeeded" },
            );
            j.batch = Some(b);
            if !open {
                j.attempts = 1;
                j.finished_at = Some(ts(-90000));
                j.result = Some("{}".into());
            }
            let id = s.insert(j).await?;
            if !open {
                s.execs.push((
                    id,
                    1,
                    "w-live-1",
                    ts(-90010),
                    Some(ts(-90000)),
                    "ok",
                    None,
                    None,
                    Some(10000),
                ));
            }
        }
    }
    // critical: 8 ready jobs, priorities 0..7
    for k in 1..=8 {
        let mut j = job(3, &format!("anchor:crit-{k}"), "ready");
        j.priority = k as i16 - 1;
        s.insert(j).await?;
    }
    // tenants in webhooks
    for (ti, (tenant, cnt)) in [("42", 5), ("\"42\"", 1), ("42.0", 1)]
        .into_iter()
        .enumerate()
    {
        for k in 0..cnt {
            let mut j = job(5, &format!("anchor:tenant-{ti}-{k}"), "ready");
            j.class = "Webhook::DeliverJob";
            j.args = format!("{{\"tenant_id\":{tenant}}}");
            s.insert(j).await?;
        }
    }
    // Recurring tasks and executions.
    for (id, key, class, queue, enabled) in [
        (1_i64, "hourly-sync", "SyncJob", 1_i64, true),
        (2, "pulse-5m", "PulseJob", 5, true),
        (3, "nightly-report", "ReportJob", 6, true),
        (4, "disabled-task", "NoopJob", 1, false),
    ] {
        sqlx::query("INSERT INTO recurring_tasks (id, key, job_class, schedule, args, queue_id, enabled, last_enqueued_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,NULL,?,?)")
            .bind(id).bind(key).bind(class).bind("0 * * * *").bind("{\"task\":true}").bind(queue).bind(enabled)
            .bind(NOW).bind(NOW).execute(&mut s.c).await?;
    }
    let mut rid = 1_i64;
    for (day, hours) in [(-1_i64, 0..24), (0, 0..12)] {
        for h in hours {
            let tick = ts(day * 86400 + h * 3600 - 12 * 3600);
            sqlx::query("INSERT INTO recurring_executions (id, recurring_task_id, scheduled_at, job_id, created_at) VALUES (?,?,?,NULL,?)")
                .bind(rid).bind(1).bind(tick).bind(NOW).execute(&mut s.c).await?;
            rid += 1;
        }
    }
    // Generated rows (scale 1 sizes): pruned history of succeeded jobs plus a spread of states.
    let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let n = 20_000 * scale as i64 / 100; // keep the first slice small; steps do not depend on volume
    for i in 0..n {
        let q = [1, 2, 4, 5, 6, 7][rng.below(6) as usize] as i64;
        let age = (rng.below(1000) as i64 + 1) * 86400 / 2;
        let class = [
            "Billing::ChargeInvoiceJob",
            "Mailer::DigestJob",
            "Report::BuildJob",
            "Sync::PullJob",
        ][rng.below(4) as usize];
        let status = [
            "succeeded",
            "succeeded",
            "succeeded",
            "succeeded",
            "failed",
            "discarded",
            "cancelled",
        ][rng.below(7) as usize];
        let mut j = job(q, "", status);
        j.key = None;
        j.class = class;
        j.args = format!("{{\"n\":{i}}}");
        j.attempts = 1;
        j.created_at = ts(-age - 60);
        j.run_at = ts(-age - 60);
        j.finished_at = Some(ts(-age));
        if status == "succeeded" {
            j.result = Some("{}".into());
        }
        if status == "failed" || status == "discarded" {
            j.last_error = Some("RuntimeError: nope".into());
        }
        let id = s.insert(j).await?;
        let (o, ec, em) = if status == "succeeded" {
            ("ok", None, None)
        } else {
            ("error", Some("RuntimeError"), Some("nope"))
        };
        if status != "cancelled" {
            s.execs.push((
                id,
                1,
                "w-live-1",
                ts(-age - 2),
                Some(ts(-age)),
                o,
                ec,
                em,
                Some(2000),
            ));
        } else {
            // cancelled before running: no execution, attempts 0
            sqlx::query("UPDATE jobs SET attempts = 0 WHERE id = ?")
                .bind(id)
                .execute(&mut s.c)
                .await?;
        }
    }
    s.flush_execs().await?;
    Ok(())
}
