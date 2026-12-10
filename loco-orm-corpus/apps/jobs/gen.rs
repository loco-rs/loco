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
    /// Uniform in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Index drawn with Zipf weights `1/k^s`, k = 1..=n.
    fn zipf(&mut self, n: usize, s: f64) -> usize {
        let total: f64 = (1..=n).map(|k| 1.0 / (k as f64).powf(s)).sum();
        let mut x = self.unit() * total;
        for k in 1..=n {
            x -= 1.0 / (k as f64).powf(s);
            if x <= 0.0 {
                return k - 1;
            }
        }
        n - 1
    }
    /// Log-normal milliseconds with the given median.
    fn lognormal_ms(&mut self, median: f64, sigma: f64) -> i32 {
        let u1 = self.unit().max(1e-12);
        let u2 = self.unit();
        let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
        ((median * (sigma * z).exp()).round() as i64).clamp(1, 600_000) as i32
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
    concurrency_key: Option<String>,
    legacy: Option<&'static str>,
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
        concurrency_key: None,
        legacy: None,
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
    last_attempts: i32,
}

impl Seeder {
    async fn insert(&mut self, j: J) -> Result<i64, sqlx::Error> {
        let id = self.next_job;
        self.next_job += 1;
        self.last_attempts = j.attempts;
        sqlx::query("INSERT INTO jobs (id, queue_id, job_class, args, result, priority, status, run_at, attempts, max_attempts, locked_by, locked_at, finished_at, last_error, idempotency_key, concurrency_key, batch_id, parent_job_id, legacy_queue_name, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(j.queue).bind(j.class).bind(&j.args).bind(&j.result).bind(j.priority)
            .bind(j.status).bind(&j.run_at).bind(j.attempts).bind(j.max_attempts).bind(j.locked_by)
            .bind(&j.locked_at).bind(&j.finished_at).bind(&j.last_error).bind(&j.key).bind(&j.concurrency_key)
            .bind(j.batch).bind(j.parent).bind(j.legacy).bind(j.lock_version).bind(&j.created_at).bind(&j.created_at)
            .execute(&mut self.c).await?;
        Ok(id)
    }

    fn last_attempts(&self) -> i32 {
        self.last_attempts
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
    seed_with(url, seed, scale, &[]).await
}

/// `(seed, scale, shape-set)` (CONVENTIONS section 1). `base` is always on; each id in `shapes`
/// adds its SPEC 5.3 rows. Unknown ids are ignored (they contribute no rows).
pub async fn seed_with(
    url: &str,
    seed: u64,
    scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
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
        ("w-live-3", "default,mailers", -15),
        ("w-live-4", "webhooks,reports", -30),
        ("w-live-5", "imports,low", -45),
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
        last_attempts: 0,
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
    generated(&mut s, &mut rng_for(seed), scale).await?;
    apply_shapes(&mut s, scale, shapes).await?;
    s.flush_execs().await?;
    Ok(())
}

fn rng_for(seed: u64) -> Rng {
    Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
}

const LIVE: [&str; 5] = ["w-live-1", "w-live-2", "w-live-3", "w-live-4", "w-live-5"];
/// Queues by Zipf rank over the eight non-`unused` queues (SPEC 5.2).
const ZIPF_QUEUES: [i64; 8] = [1, 2, 5, 4, 7, 6, 3, 8];
/// 2023-03-01 .. NOW in seconds, and 2023-08-01 as an offset from the start.
const HISTORY: i64 = 1096 * 86400;
const LEGACY_CUTOFF: i64 = 153 * 86400;

fn tsu(off: i64, micros: i64) -> String {
    let dt = chrono::DateTime::from_timestamp(NOW_SECS + off, 0).unwrap();
    format!("{}.{:06}", dt.format("%Y-%m-%d %H:%M:%S"), micros)
}

/// Class name by Zipf rank: the four historical names first, then `Gen::ClassNNJob`.
fn class_for(rank: usize) -> &'static str {
    const NAMES: [&str; 40] = [
        "Billing::ChargeInvoiceJob",
        "Mailer::DigestJob",
        "Report::BuildJob",
        "Sync::PullJob",
        "Gen::Class05Job",
        "Gen::Class06Job",
        "Gen::Class07Job",
        "Gen::Class08Job",
        "Gen::Class09Job",
        "Gen::Class10Job",
        "Gen::Class11Job",
        "Gen::Class12Job",
        "Gen::Class13Job",
        "Gen::Class14Job",
        "Gen::Class15Job",
        "Gen::Class16Job",
        "Gen::Class17Job",
        "Gen::Class18Job",
        "Gen::Class19Job",
        "Gen::Class20Job",
        "Gen::Class21Job",
        "Gen::Class22Job",
        "Gen::Class23Job",
        "Gen::Class24Job",
        "Gen::Class25Job",
        "Gen::Class26Job",
        "Gen::Class27Job",
        "Gen::Class28Job",
        "Gen::Class29Job",
        "Gen::Class30Job",
        "Gen::Class31Job",
        "Gen::Class32Job",
        "Gen::Class33Job",
        "Gen::Class34Job",
        "Gen::Class35Job",
        "Gen::Class36Job",
        "Gen::Class37Job",
        "Gen::Class38Job",
        "Gen::Class39Job",
        "Gen::Class40Job",
    ];
    NAMES[rank]
}

/// A job with the SPEC 5.2 columns drawn (queue, class, priority, keys), status still to apply.
fn drawn(rng: &mut Rng, i: i64, status: &'static str) -> J {
    let q = ZIPF_QUEUES[rng.zipf(8, 1.1)];
    let mut j = job(q, "", status);
    j.key = None;
    j.class = class_for(rng.zipf(40, 1.0));
    j.args = format!("{{\"n\":{i}}}");
    j.priority = match rng.below(10) {
        0 => -10,
        1 => 10,
        _ => 0,
    };
    if rng.below(100) < 3 {
        j.key = Some(format!("gen:{i}"));
    }
    if rng.below(100) < 5 {
        j.concurrency_key = Some(format!("ck-{}", rng.below(12) + 1));
    }
    j
}

/// Attempts for a job that ran: 1 (90%), 2-5 (9.5%), 6-25 (0.5%).
fn attempts_drawn(rng: &mut Rng) -> i32 {
    match rng.below(1000) {
        0..=899 => 1,
        900..=994 => 2 + rng.below(4) as i32,
        _ => 6 + rng.below(20) as i32,
    }
}

impl Seeder {
    /// Insert a job that ran `attempts` times ending at `end` seconds before NOW (offset),
    /// writing its executions: errors first, the last per `status`.
    async fn finished_job(
        &mut self,
        mut j: J,
        end: i64,
        rng: &mut Rng,
    ) -> Result<i64, sqlx::Error> {
        let status = j.status;
        let mut attempts = if status == "cancelled" {
            0
        } else {
            attempts_drawn(rng)
        };
        if status == "failed" || status == "discarded" {
            attempts = attempts.max(1);
        }
        j.attempts = attempts;
        j.finished_at = Some(ts(end));
        if status == "succeeded" {
            j.result = Some("{}".into());
        }
        if status == "failed" || status == "discarded" {
            j.last_error = Some("RuntimeError: nope".into());
        }
        let id = self.insert(j).await?;
        for a in 1..=attempts {
            let last = a == attempts;
            let (o, ec, em) = if last && status == "succeeded" {
                ("ok", None, None)
            } else {
                ("error", Some("RuntimeError"), Some("nope"))
            };
            let ms = rng.lognormal_ms(180.0, 1.0);
            let fin_off = end - 60 * (attempts - a) as i64;
            let start_us = (ms as i64) * 1000;
            self.execs.push((
                id,
                a,
                LIVE[rng.below(5) as usize],
                tsu(fin_off - 1, 1_000_000 - start_us.min(999_999)),
                Some(tsu(fin_off, 0)),
                o,
                ec,
                em,
                Some(ms),
            ));
        }
        Ok(id)
    }
}

async fn generated(s: &mut Seeder, rng: &mut Rng, scale: u32) -> Result<(), sqlx::Error> {
    let total = 20_000 * scale as i64; // SPEC 5.2: 20,000 jobs at scale 1
    let mut i = 0_i64;
    let mut made = 0_i64;

    // Batches: 50 per scale, 2..200 jobs each, 90% finished.
    let first_batch = 5_i64;
    for b in 0..50 * scale as i64 {
        let id = first_batch + b;
        let size = 2 + rng.below(199) as i64;
        let finished = rng.below(10) < 9;
        sqlx::query("INSERT INTO batches (id, label, total_jobs, pending_jobs, failed_jobs, on_finish_class, finished_at, created_at, updated_at) VALUES (?,?,0,0,0,NULL,NULL,?,?)")
            .bind(id).bind(format!("gen-batch-{b:03}")).bind(NOW).bind(NOW).execute(&mut s.c).await?;
        let mut pending = 0;
        let mut failed = 0;
        let mut last_end = -86400;
        for k in 0..size {
            i += 1;
            made += 1;
            let age = rng.below(HISTORY as u64) as i64 + 3600;
            let st = match rng.below(100) {
                0..=3 => "failed",
                4..=5 => "discarded",
                6 => "cancelled",
                _ => "succeeded",
            };
            let pend = !finished && k == 0;
            let mut j = drawn(rng, i, if pend { "ready" } else { st });
            j.batch = Some(id);
            j.created_at = ts(-age - 60);
            j.run_at = ts(-age - 60);
            if pend {
                pending += 1;
                j.run_at = ts(-3600);
                s.insert(j).await?;
                continue;
            }
            if matches!(st, "failed" | "discarded") {
                failed += 1;
            }
            last_end = -age;
            s.finished_job(j, -age, rng).await?;
        }
        let fin = if finished { Some(ts(last_end)) } else { None };
        sqlx::query("UPDATE batches SET total_jobs = ?, pending_jobs = ?, failed_jobs = ?, finished_at = ? WHERE id = ?")
            .bind(size).bind(pending).bind(failed).bind(fin).bind(id).execute(&mut s.c).await?;
    }

    // Recurring tasks 5..12 and their ticks (about 2,000), each tick's job of the task's class.
    let tasks: [(i64, &str, &str, i64, bool, &str, i64, i64); 8] = [
        (
            5,
            "gen-task-05",
            "Gen::Task05Job",
            1,
            true,
            "0 * * * *",
            3600,
            240,
        ),
        (
            6,
            "gen-task-06",
            "Gen::Task06Job",
            2,
            true,
            "0 * * * *",
            3600,
            240,
        ),
        (
            7,
            "gen-task-07",
            "Gen::Task07Job",
            5,
            true,
            "0 * * * *",
            3600,
            240,
        ),
        (
            8,
            "gen-task-08",
            "Gen::Task08Job",
            6,
            true,
            "0 * * * *",
            3600,
            250,
        ),
        (
            9,
            "gen-task-09",
            "Gen::Task09Job",
            7,
            false,
            "0 * * * *",
            3600,
            250,
        ),
        (
            10,
            "gen-task-10",
            "Gen::Task10Job",
            4,
            true,
            "0 3 * * *",
            86400,
            260,
        ),
        (
            11,
            "gen-task-11",
            "Gen::Task11Job",
            1,
            true,
            "0 4 * * *",
            86400,
            260,
        ),
        (
            12,
            "gen-task-12",
            "Gen::Task12Job",
            6,
            true,
            "0 5 * * *",
            86400,
            260,
        ),
    ];
    let mut rid = 100_i64;
    for (tid, key, class, queue, enabled, sched, step, ticks) in tasks {
        sqlx::query("INSERT INTO recurring_tasks (id, key, job_class, schedule, args, queue_id, enabled, last_enqueued_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,NULL,?,?)")
            .bind(tid).bind(key).bind(class).bind(sched).bind("{\"task\":true}").bind(queue).bind(enabled)
            .bind(NOW).bind(NOW).execute(&mut s.c).await?;
        for t in 1..=ticks {
            let at = -t * step - 7200;
            let job_id = if rng.below(5) == 0 {
                None
            } else {
                i += 1;
                made += 1;
                let mut j = job(queue, "", "succeeded");
                j.key = None;
                j.class = class;
                j.args = format!("{{\"n\":{i}}}");
                j.created_at = ts(at);
                j.run_at = ts(at);
                Some(s.finished_job(j, at + 5, rng).await?)
            };
            sqlx::query("INSERT INTO recurring_executions (id, recurring_task_id, scheduled_at, job_id, created_at) VALUES (?,?,?,?,?)")
                .bind(rid).bind(tid).bind(ts(at)).bind(job_id).bind(NOW).execute(&mut s.c).await?;
            rid += 1;
        }
    }

    // The rest: SPEC 5.2 status mix over the remaining job budget.
    while made < total {
        i += 1;
        made += 1;
        let p = rng.below(10_000);
        // per-10,000: succeeded 8600, failed 150, discarded 50, cancelled 50, ready 500,
        // scheduled 600, claimed 30, blocked 20.
        let status = match p {
            0..=8599 => "succeeded",
            8600..=8749 => "failed",
            8750..=8799 => "discarded",
            8800..=8849 => "cancelled",
            8850..=9349 => "ready",
            9350..=9949 => "scheduled",
            9950..=9979 => "claimed",
            _ => "blocked",
        };
        let age = rng.below(HISTORY as u64) as i64 + 3600;
        let mut j = drawn(rng, i, status);
        j.created_at = ts(-age - 60);
        if age < HISTORY - LEGACY_CUTOFF {
            // newer than 2023-08-01: no legacy name
        } else {
            j.legacy = Some(QUEUES[(j.queue - 1) as usize].1);
        }
        match status {
            "succeeded" | "failed" | "discarded" | "cancelled" => {
                j.run_at = ts(-age - 60);
                s.finished_job(j, -age, rng).await?;
            }
            "ready" => {
                let recent = rng.below(7 * 86400) as i64 + 60;
                j.created_at = ts(-recent - 60);
                j.run_at = ts(-recent);
                if j.queue == 3 {
                    j.queue = 1; // critical's ready set is the SPEC 5.1 anchor
                }
                s.insert(j).await?;
            }
            "scheduled" => {
                let recent = rng.below(7 * 86400) as i64;
                j.created_at = ts(-recent - 60);
                j.run_at = if rng.below(100) == 0 {
                    ts(-(rng.below(3600) as i64) - 1)
                } else {
                    ts(rng.below(7 * 86400) as i64 + 1)
                };
                if j.queue == 3 {
                    j.queue = 1;
                }
                s.insert(j).await?;
            }
            "claimed" => {
                if j.queue == 3 || j.queue == 8 {
                    j.queue = 1;
                }
                let w = LIVE[rng.below(5) as usize];
                let at = -(rng.below(50) as i64) - 1;
                j.attempts = 1 + rng.below(3) as i32;
                j.locked_by = Some(w);
                j.locked_at = Some(ts(at));
                j.created_at = ts(at - 3600);
                j.run_at = ts(at - 60);
                let (id, n) = (s.insert(j).await?, 0);
                let _ = n;
                let attempts = s.last_attempts();
                s.running_history(id, attempts, w, at);
            }
            _ => {
                // blocked on anchor:ready-1 (job 1), which is never succeeded
                j.parent = Some(1);
                j.created_at = ts(-3600);
                j.run_at = ts(-3600);
                s.insert(j).await?;
            }
        }
    }
    Ok(())
}

// ---- SPEC 5.3 shapes ---------------------------------------------------------------------
/// A failed shape job: `last_error` and one `error` execution carrying `msg`.
async fn failed_with(
    s: &mut Seeder,
    class: &str,
    msg: String,
    exec_msg: Option<&'static str>,
) -> Result<i64, sqlx::Error> {
    let mut j = job(1, "x", "failed");
    j.key = None;
    j.args = "{}".to_string();
    j.attempts = 1;
    j.finished_at = Some(ts(-3000));
    j.run_at = ts(-3600);
    j.last_error = Some(msg);
    let id = {
        // class is borrowed for the insert only
        let mut jj = j;
        jj.class = "Shape::Job";
        let mut q = sqlx::query("INSERT INTO jobs (id, queue_id, job_class, args, result, priority, status, run_at, attempts, max_attempts, locked_by, locked_at, finished_at, last_error, idempotency_key, concurrency_key, batch_id, parent_job_id, legacy_queue_name, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)");
        let id = s.next_job;
        s.next_job += 1;
        q = q
            .bind(id)
            .bind(jj.queue)
            .bind(class)
            .bind(jj.args.clone())
            .bind(jj.result.clone())
            .bind(jj.priority)
            .bind(jj.status)
            .bind(jj.run_at.clone())
            .bind(jj.attempts)
            .bind(jj.max_attempts)
            .bind(jj.locked_by)
            .bind(jj.locked_at.clone())
            .bind(jj.finished_at.clone())
            .bind(jj.last_error.clone())
            .bind(jj.key.clone())
            .bind(jj.concurrency_key.clone())
            .bind(jj.batch)
            .bind(jj.parent)
            .bind(jj.legacy)
            .bind(jj.lock_version)
            .bind(jj.created_at.clone())
            .bind(jj.created_at.clone());
        q.execute(&mut s.c).await?;
        id
    };
    s.execs.push((
        id,
        1,
        "w-live-1",
        ts(-3500),
        Some(ts(-3400)),
        "error",
        Some("Shape::Error"),
        exec_msg,
        Some(100),
    ));
    Ok(id)
}

async fn apply_shapes(s: &mut Seeder, scale: u32, shapes: &[String]) -> Result<(), sqlx::Error> {
    let on = |id: &str| shapes.iter().any(|x| x == id);
    if on("S.sort.ties") {
        for _ in 0..500 {
            let mut j = job(1, "x", "ready");
            j.key = None;
            j.class = "Shape::TieJob";
            j.args = "{}".to_string();
            j.run_at = ts(-600);
            s.insert(j).await?;
        }
    }
    if on("S.int.bounds") {
        for (n, p) in [-32768_i16, -1, 0, 32767].into_iter().enumerate() {
            let mut j = job(1, "x", "ready");
            j.key = Some(format!("shape:prio:{n}"));
            j.class = "Shape::BoundsJob";
            j.priority = p;
            s.insert(j).await?;
        }
        let mut j = job(1, "x", "ready");
        j.key = Some("shape:max-attempts".to_string());
        j.class = "Shape::BoundsJob";
        j.max_attempts = i32::MAX;
        s.insert(j).await?;
        if scale >= 10 {
            // ids above the 32-bit range; the highest generated id is 2^31 + 7.
            s.next_job = (1_i64 << 31) + 7;
            let mut j = job(1, "x", "ready");
            j.key = Some("shape:big-id".to_string());
            j.class = "Shape::BoundsJob";
            s.insert(j).await?;
        }
    }
    if on("S.time.precision") {
        for (n, (off, micros)) in [(-3000_i64, 1_i64), (-2999, 999_999), (0, 0)]
            .into_iter()
            .enumerate()
        {
            let mut j = job(1, "x", "succeeded");
            j.key = Some(format!("shape:time:{n}"));
            j.class = "Shape::TimeJob";
            j.run_at = tsu(off, micros);
            j.finished_at = Some(tsu(off + 1, micros));
            s.insert(j).await?;
        }
    }
    if on("S.uni.normalization") || on("S.uni.astral") || on("S.uni.bidi_invisible") {
        let mut msgs: Vec<String> = Vec::new();
        if on("S.uni.normalization") {
            msgs.push("caf\u{e9} / cafe\u{301}".into()); // NFC vs NFD
            msgs.push("\u{212b} \u{c5} A\u{30a}".into()); // angstrom, A-ring, A + ring
        }
        if on("S.uni.astral") {
            msgs.push("boom \u{1F4A5} \u{1F9D1}\u{200D}\u{1F4BB} done".into());
            let mut long = "a".repeat(199);
            long.push('\u{1F600}'); // the 200th code point is astral
            long.push_str(&"b".repeat(50));
            msgs.push(long);
        }
        if on("S.uni.bidi_invisible") {
            msgs.push("abc \u{5E9}\u{5DC}\u{5D5}\u{5DD} def".into()); // RTL text
            msgs.push("zero\u{200B}width\u{200D}joiner\u{FEFF}".into());
            msgs.push("e\u{301}\u{302}\u{303} combining".into());
            msgs.push("\u{202E}evil\u{202C}".into());
        }
        for m in msgs {
            failed_with(
                s,
                "Shape::UniJob",
                m.clone(),
                Some(Box::leak(m.into_boxed_str())),
            )
            .await?;
        }
    }
    if on("S.str.empty_ws") || on("S.str.quoting") || on("S.str.like_meta") || on("S.str.large_1mb")
    {
        let mut msgs: Vec<(String, String)> = Vec::new();
        if on("S.str.empty_ws") {
            msgs.push(("Shape::Empty".into(), String::new()));
            msgs.push(("Shape::Space".into(), "   \t\n  ".into()));
        }
        if on("S.str.quoting") {
            msgs.push((
                "Shape::\"Quote\"".into(),
                "it's \"quoted\" \\ back\\slash 'x'".into(),
            ));
        }
        if on("S.str.like_meta") {
            msgs.push(("Shape::100%_Job".into(), "50% off_sale [x] ^$".into()));
        }
        if on("S.str.large_1mb") {
            msgs.push(("Shape::LargeJob".into(), "x".repeat(1 << 20)));
        }
        for (class, m) in msgs {
            failed_with(s, &class, m, None).await?;
        }
        if on("S.str.quoting") || on("S.str.like_meta") || on("S.str.empty_ws") {
            sqlx::query("INSERT INTO batches (id, label, total_jobs, pending_jobs, failed_jobs, on_finish_class, finished_at, created_at, updated_at) VALUES (?,?,0,0,0,NULL,NULL,?,?)")
                .bind(900).bind("it's \"b\" 100%_\\").bind(NOW).bind(NOW).execute(&mut s.c).await?;
        }
    }
    if on("S.json.null") || on("S.json.structure") {
        let mut docs: Vec<(String, Option<String>)> = Vec::new();
        if on("S.json.null") {
            docs.push(("{}".into(), Some("null".into()))); // JSON null
            docs.push(("{}".into(), None)); // SQL NULL
        }
        if on("S.json.structure") {
            let deep = format!("{}1{}", "[".repeat(64), "]".repeat(64));
            docs.push((deep, Some("{}".into())));
            docs.push(("{\"k\":1,\"k\":2}".into(), Some("{\"a\":1,\"a\":2}".into())));
            docs.push((
                "{\"big\":9007199254740993,\"max\":9223372036854775807}".into(),
                Some("[9007199254740993, 9223372036854775807]".into()),
            ));
            docs.push(("{\"huge\":1e400}".into(), Some("1e400".into())));
        }
        for (args, result) in docs {
            let mut j = job(1, "x", "succeeded");
            j.key = None;
            j.class = "Shape::JsonJob";
            j.args = args;
            j.result = result;
            j.run_at = ts(-3000);
            j.finished_at = Some(ts(-2990));
            s.insert(j).await?;
        }
    }
    if on("S.rows.single") {
        // Exactly one job in `reports`: keep the lowest-id one, drop the rest and what points at them.
        let keep: Option<i64> = sqlx::query_scalar("SELECT MIN(id) FROM jobs WHERE queue_id = 6")
            .fetch_one(&mut s.c)
            .await?;
        if let Some(keep) = keep {
            let gone: Vec<i64> =
                sqlx::query_scalar("SELECT id FROM jobs WHERE queue_id = 6 AND id <> ?")
                    .bind(keep)
                    .fetch_all(&mut s.c)
                    .await?;
            // Executions are still queued in memory; drop the ones whose job goes away.
            s.execs.retain(|e| !gone.contains(&e.0));
            for stmt in [
                "UPDATE jobs SET parent_job_id = NULL WHERE parent_job_id IN (SELECT id FROM jobs WHERE queue_id = 6 AND id <> ?)",
                "UPDATE recurring_executions SET job_id = NULL WHERE job_id IN (SELECT id FROM jobs WHERE queue_id = 6 AND id <> ?)",
                "DELETE FROM job_executions WHERE job_id IN (SELECT id FROM jobs WHERE queue_id = 6 AND id <> ?)",
                "DELETE FROM jobs WHERE queue_id = 6 AND id <> ?",
            ] {
                sqlx::query(stmt).bind(keep).execute(&mut s.c).await?;
            }
        }
    }
    if on("S.null.heavy") {
        sqlx::query("UPDATE jobs SET last_error = NULL, concurrency_key = NULL WHERE job_class NOT LIKE 'Shape::%' AND (idempotency_key IS NULL OR idempotency_key NOT LIKE 'anchor:%')")
            .execute(&mut s.c).await?;
        sqlx::query("UPDATE jobs SET idempotency_key = NULL WHERE job_class NOT LIKE 'Shape::%' AND idempotency_key NOT LIKE 'anchor:%'")
            .execute(&mut s.c).await?;
    }
    if on("S.rows.empty") {
        for stmt in [
            "UPDATE jobs SET batch_id = NULL WHERE batch_id IS NOT NULL AND (idempotency_key IS NULL OR idempotency_key NOT LIKE 'anchor:%')",
            "DELETE FROM batches WHERE id > 4",
            "DELETE FROM workers WHERE id > 3",
        ] {
            sqlx::query(stmt).execute(&mut s.c).await?;
        }
    }
    Ok(())
}
