/// `SQLite` based background job queue provider
use std::time::Duration;

mod writer;

pub use super::sql::{Job, JobData, JobId, JobRegistry, RunOpts};
#[cfg(loco_db)]
use super::transactional::{self, SameDatabase};
use super::unreachable::QueueUnreachable;
use super::{
    process::{self, Processes},
    sql::{in_list, stored, to_job, Claim, Completed, Driver},
    JobHandler, JobStatus, NewJob, Queue, QueueProvider, RetryPolicy,
};
use crate::{
    config::{RetentionConfig, SqliteQueueConfig, WorkerProcessConfig},
    Result,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
pub use sqlx::SqlitePool;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    AssertSqlSafe, ConnectOptions, QueryBuilder, Row, SqliteConnection,
};
use std::fmt::Write;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, trace};

/// `Driver` implementation delegating to the `SQLite`-specific
/// `dequeue`/`complete_job`/`fail_job` free functions below.
pub struct SqliteDriver;

impl Driver for SqliteDriver {
    type Pool = SqlitePool;

    fn idle_count(pool: &Self::Pool) -> usize {
        pool.num_idle()
    }

    async fn dequeue(
        pool: &Self::Pool,
        tags: &[String],
        claim: Claim<'_>,
    ) -> crate::Result<Option<Job>> {
        dequeue(pool, tags, claim).await
    }

    async fn complete_and_dequeue(
        pool: &Self::Pool,
        job: &Job,
        tags: &[String],
        claim: Claim<'_>,
    ) -> crate::Result<Completed> {
        // As for Postgres: without a process nobody would find a job that a stopping worker claimed.
        if let Some(claim) = claim
            && job.interval.is_none()
        {
            let next = complete_and_dequeue(pool, job, tags, claim).await?;
            return Ok(Completed::AndClaimed(next.map(Box::new)));
        }
        complete_job(pool, &job.id, job.interval, claim).await?;
        Ok(Completed::Only)
    }

    async fn complete_job(
        pool: &Self::Pool,
        id: &JobId,
        interval: Option<i64>,
        claim: Claim<'_>,
    ) -> crate::Result<()> {
        complete_job(pool, id, interval, claim).await
    }

    async fn fail_job(
        pool: &Self::Pool,
        id: &JobId,
        error: &crate::Error,
        claim: Claim<'_>,
    ) -> crate::Result<()> {
        fail_job(pool, id, error, claim).await
    }

    async fn record_attempt(
        pool: &Self::Pool,
        id: &JobId,
        error: &crate::Error,
        claim: Claim<'_>,
    ) -> crate::Result<u32> {
        let (message, backtrace) = super::error_parts(error);
        let attempts: Option<i64> = sqlx::query_scalar(
            "UPDATE sqlt_loco_queue SET attempts = attempts + 1, last_error = $2, backtrace = $3 \
             WHERE id = $1 AND ($4 IS NULL OR (process_id = $4 AND status IN ('processing', 'running'))) \
             RETURNING attempts",
        )
        .bind(id)
        .bind(message)
        .bind(backtrace)
        .bind(claim)
        .fetch_optional(pool)
        .await?;
        // No row: the job went to another worker, and the write that follows
        // finds the same.
        Ok(attempts.map_or(0, |attempts| u32::try_from(attempts).unwrap_or(u32::MAX)))
    }

    async fn retry_job(
        pool: &Self::Pool,
        id: &JobId,
        run_at: DateTime<Utc>,
        claim: Claim<'_>,
    ) -> crate::Result<()> {
        requeue_unless_twin(
            pool,
            id,
            JobStatus::Processing,
            JobStatus::Cancelled,
            Some(run_at),
            claim,
        )
        .await?;
        Ok(())
    }

    async fn heartbeat(pool: &Self::Pool, id: &JobId) -> crate::Result<()> {
        sqlx::query(
            "UPDATE sqlt_loco_queue SET updated_at = CURRENT_TIMESTAMP WHERE id = $1 AND status = $2",
        )
        .bind(id)
        .bind(stored(&JobStatus::Processing))
        .execute(pool)
        .await?;
        Ok(())
    }
}

/// The `SQLite` [`QueueProvider`].
pub struct SqliteQueue {
    pub pool: SqlitePool,
    pub registry: Arc<tokio::sync::Mutex<JobRegistry>>,
    pub run_opts: RunOpts,
    pub token: CancellationToken,
    /// Rouses the workers of `registry`.
    wake: process::Wake,
    /// Writes the jobs of concurrent calls.
    writer: writer::Writer,
    /// Set once the tables exist.
    ready: tokio::sync::OnceCell<()>,
    /// The queue's database file; empty for one in memory.
    #[cfg(loco_db)]
    file: tokio::sync::OnceCell<String>,
    /// The app's pools whose database the queue is in, or is not.
    #[cfg(loco_db)]
    apps: SameDatabase,
}

/// The file of the database a connection is on; empty for one in memory.
#[cfg(loco_db)]
const DATABASE_FILE: &str =
    "SELECT COALESCE(file, '') FROM pragma_database_list WHERE name = 'main'";

impl SqliteQueue {
    /// Creates the tables on the first call, when no worker or migration has.
    async fn ready(&self) -> Result<()> {
        self.ready
            .get_or_try_init(|| initialize_database(&self.pool))
            .await?;
        Ok(())
    }

    /// Whether `tx` is on the queue's database.
    #[cfg(loco_db)]
    async fn is_reached_by(&self, tx: &loco_orm::Current) -> Result<bool> {
        if loco_orm::Executor::dialect(tx) != loco_orm::Dialect::Sqlite {
            return Ok(false);
        }
        if let Some(known) = self.apps.known(tx) {
            return Ok(known);
        }
        let ours = self
            .file
            .get_or_try_init(|| sqlx::query_scalar(DATABASE_FILE).fetch_one(&self.pool))
            .await?;
        let theirs = loco_orm::raw::query::<(String,)>(DATABASE_FILE)
            .first()
            .on(tx)
            .await?;
        let reached = !ours.is_empty() && theirs.is_some_and(|(theirs,)| theirs == *ours);
        self.apps.remember(tx, reached);
        Ok(reached)
    }

    /// Creates the tables in `tx` when they do not exist. `tx` can hold the
    /// write lock, which [`SqliteQueue::ready`] would wait for.
    #[cfg(loco_db)]
    async fn ready_in(&self, tx: &loco_orm::Current) -> Result<()> {
        if self.ready.initialized() {
            return Ok(());
        }
        let columns: Vec<(String, i64)> =
            sqlx::query_as(TABLE_COLUMNS).fetch_all(&self.pool).await?;
        if is_set_up(&columns) {
            // Another call can have set it meanwhile.
            let _ = self.ready.set(());
            return Ok(());
        }
        // Not remembered: `tx` can still roll back.
        let columns = loco_orm::raw::query::<(String, i64)>(TABLE_COLUMNS)
            .all()
            .on(tx)
            .await?;
        if !is_set_up(&columns) {
            for statement in setup_statements(&columns) {
                loco_orm::raw::execute(&statement).run().on(tx).await?;
            }
        }
        Ok(())
    }
}

#[async_trait]
impl QueueProvider for SqliteQueue {
    async fn enqueue(
        &self,
        class: String,
        _queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
    ) -> Result<Option<String>> {
        self.ready().await?;
        Ok(Some(
            add(
                &self.pool,
                &self.writer,
                &class,
                args,
                chrono::Utc::now(),
                None,
                tags,
                priority,
            )
            .await
            .map_err(Box::from)?,
        ))
    }

    async fn enqueue_batch(
        &self,
        class: String,
        _queue: Option<String>,
        jobs: Vec<(serde_json::Value, Option<i32>)>,
        tags: Option<Vec<String>>,
    ) -> Result<Vec<JobId>> {
        self.ready().await?;
        enqueue_batch(&self.pool, &class, jobs, tags).await
    }

    async fn enqueue_at(
        &self,
        class: String,
        _queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        self.ready().await?;
        Ok(Some(
            add(
                &self.pool,
                &self.writer,
                &class,
                args,
                run_at,
                None,
                tags,
                priority,
            )
            .await
            .map_err(Box::from)?,
        ))
    }

    async fn enqueue_unique(
        &self,
        class: String,
        _queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        key: String,
    ) -> Result<Option<String>> {
        self.ready().await?;
        Ok(Some(
            enqueue_unique(&self.pool, &class, args, tags, priority, &key).await?,
        ))
    }

    #[cfg(loco_db)]
    async fn enqueue_in(
        &self,
        tx: &loco_orm::Current,
        jobs: &[NewJob],
    ) -> Result<Option<Vec<JobId>>> {
        if !self.is_reached_by(tx).await? {
            return Ok(None);
        }
        self.ready_in(tx).await?;
        let ids =
            transactional::insert(tx, "sqlt_loco_queue", UNIQUE_QUEUED, timestamp, jobs).await?;
        Ok(Some(ids))
    }

    fn jobs_added(&self, count: usize, _tags: Option<&[String]>) {
        self.wake.jobs(count);
    }

    fn prepare(&self, job: &mut NewJob) -> Result<()> {
        job.id = Some(job.id_or_new());
        Ok(())
    }

    async fn enqueue_deferred(&self, jobs: Vec<NewJob>) -> Result<()> {
        self.ready().await?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        for job in &jobs {
            insert_with_id(&mut tx, job).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn report_failures_to(&self, errors: crate::error_reporter::ErrorReporter) {
        self.registry.lock().await.report_failures_to(errors);
    }

    async fn register_handler(&self, name: String, handler: JobHandler) -> Result<()> {
        let mut registry = self.registry.lock().await;
        registry.insert_handler(name, handler)
    }

    async fn set_retry_policy(&self, name: String, policy: RetryPolicy) -> Result<()> {
        self.registry.lock().await.set_retry_policy(name, policy)
    }

    async fn run(&self, tags: Vec<String>) -> Result<()> {
        if let Some(reaper) = self.run_opts.reaper.clone() {
            let pool = self.pool.clone();
            let token = self.token.clone();
            let max_recoveries = self.run_opts.process.max_recoveries;
            tokio::spawn(async move {
                let interval = std::time::Duration::from_secs(reaper.interval_seconds);
                loop {
                    tokio::select! {
                        () = token.cancelled() => break,
                        () = tokio::time::sleep(interval) => {
                            if let Err(err) = reap(&pool, reaper.age_minutes, max_recoveries).await {
                                tracing::error!(error = %err, "reaper: failed to requeue stale jobs");
                            }
                        }
                    }
                }
            });
        }
        if let Some(retention) = self.run_opts.retention.clone() {
            let pool = self.pool.clone();
            let token = self.token.clone();
            tokio::spawn(async move {
                let interval = std::time::Duration::from_secs(retention.interval_seconds);
                loop {
                    tokio::select! {
                        () = token.cancelled() => break,
                        () = tokio::time::sleep(interval) => {
                            if let Err(err) = apply_retention(&pool, &retention).await {
                                tracing::error!(error = %err, "retention: failed to delete finished jobs");
                            }
                        }
                    }
                }
            });
        }
        let processes = SqliteProcesses(self.pool.clone());
        let beats = processes.clone();
        let registry = self.registry.clone().lock_owned().await;
        let start = move |token: &CancellationToken, process| {
            registry.run::<SqliteDriver>(&self.pool, &self.run_opts, token, &tags, Some(&process))
        };
        process::supervise(
            processes,
            move || Ok(beats),
            &self.run_opts.process,
            self.run_opts.shutdown_timeout,
            &self.token,
            start,
        )
        .await
    }

    async fn setup(&self) -> Result<()> {
        initialize_database(&self.pool).await.map_err(Box::from)?;
        Ok(())
    }

    async fn clear(&self) -> Result<()> {
        clear(&self.pool).await.map_err(Box::from)?;
        Ok(())
    }

    async fn ping(&self) -> Result<()> {
        ping(&self.pool).await.map_err(Box::from)?;
        Ok(())
    }

    async fn get_jobs(
        &self,
        status: Option<&Vec<JobStatus>>,
        age_days: Option<i64>,
    ) -> Result<Vec<Job>> {
        let jobs = get_jobs(&self.pool, status, age_days)
            .await
            .map_err(Box::from)?;
        Ok(jobs)
    }

    async fn cancel_jobs_by_name(&self, name: &str) -> Result<()> {
        cancel_jobs_by_name(&self.pool, name).await
    }

    async fn clear_by_status(&self, status: Vec<JobStatus>) -> Result<()> {
        clear_by_status(&self.pool, status).await
    }

    async fn clear_jobs_older_than(
        &self,
        age_days: i64,
        status: Option<&Vec<JobStatus>>,
    ) -> Result<()> {
        clear_jobs_older_than(&self.pool, age_days, status).await
    }

    async fn retry_failed(&self, id: Option<&str>) -> Result<u64> {
        retry_failed(&self.pool, id).await
    }

    async fn requeue(&self, age_minutes: &i64) -> Result<()> {
        requeue(&self.pool, age_minutes).await
    }

    fn describe(&self) -> String {
        "sqlite queue".to_string()
    }

    fn shutdown(&self) -> Result<()> {
        self.token.cancel();
        Ok(())
    }
}

async fn connect(cfg: &SqliteQueueConfig) -> Result<SqlitePool> {
    let failed = |err: sqlx::Error| QueueUnreachable::wrap(&cfg.uri, err);
    let mut conn_opts: SqliteConnectOptions = cfg.uri.parse().map_err(failed)?;
    crate::sqlite_pragmas::validate(&cfg.pragmas)?;
    conn_opts = crate::sqlite_pragmas::apply(conn_opts, &cfg.uri, &cfg.pragmas);
    if !cfg.enable_logging {
        conn_opts = conn_opts.disable_statement_logging();
    }
    let pool = SqlitePoolOptions::new()
        .min_connections(cfg.min_connections)
        .max_connections(cfg.max_connections)
        .idle_timeout(Duration::from_millis(cfg.idle_timeout))
        // The connection is an open file: there is no server that may have gone.
        .test_before_acquire(false)
        .acquire_timeout(Duration::from_millis(
            cfg.connect_timeout
                .saturating_add(crate::sqlite_pragmas::open_budget_ms(&cfg.pragmas)),
        ))
        .connect_with(conn_opts)
        .await
        .map_err(failed)?;
    Ok(pool)
}

/// Columns added after the first release, on new and existing tables alike.
/// `SQLite` has no `ADD COLUMN IF NOT EXISTS`.
const LATER_COLUMNS: [(&str, &str); 7] = [
    ("priority", "INTEGER NOT NULL DEFAULT 0"),
    ("attempts", "INTEGER NOT NULL DEFAULT 0"),
    ("unique_key", "TEXT"),
    ("last_error", "TEXT"),
    ("backtrace", "TEXT"),
    ("process_id", "TEXT"),
    ("recoveries", "INTEGER NOT NULL DEFAULT 0"),
];

/// Lists the columns of the queue table, with their place in the primary key, and
/// the index [`NEXT_INDEX`] with the place `-1`.
const TABLE_COLUMNS: &str = "SELECT name, pk FROM pragma_table_info('sqlt_loco_queue') UNION ALL \
                             SELECT name, -1 FROM sqlite_master WHERE type = 'index' AND name = \
                             'idx_sqlt_queue_next'";

/// The index a worker finds its next job by. A table that has it was set up by
/// this version, since setup is one transaction.
const NEXT_INDEX: &str = "idx_sqlt_queue_next";

fn is_set_up(columns: &[(String, i64)]) -> bool {
    columns.iter().any(|(name, _)| name == NEXT_INDEX)
}

/// The statements that bring the queue's tables up to date, given the columns the
/// queue table has now (none when it does not exist).
fn setup_statements(columns: &[(String, i64)]) -> Vec<String> {
    let mut statements = vec![
        format!(
            "CREATE TABLE IF NOT EXISTS sqlt_loco_queue (
                id TEXT NOT NULL PRIMARY KEY,
                name TEXT NOT NULL,
                task_data JSON NOT NULL,
                status TEXT NOT NULL DEFAULT '{}',
                run_at TIMESTAMP NOT NULL,
                interval INTEGER,
                created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                tags JSON,
                priority INTEGER NOT NULL DEFAULT 0
            )",
            JobStatus::Queued
        ),
        "CREATE TABLE IF NOT EXISTS sqlt_loco_queue_processes (
            id TEXT NOT NULL PRIMARY KEY,
            pid INTEGER NOT NULL,
            started_at TIMESTAMP NOT NULL,
            last_heartbeat_at TIMESTAMP NOT NULL
        )"
        .to_string(),
        "DROP TABLE IF EXISTS sqlt_loco_queue_lock".to_string(),
    ];
    for (column, definition) in LATER_COLUMNS {
        let exists = if columns.is_empty() {
            column == "priority"
        } else {
            columns.iter().any(|(name, _)| name == column)
        };
        if !exists {
            statements.push(format!(
                "ALTER TABLE sqlt_loco_queue ADD COLUMN {column} {definition}"
            ));
        }
    }
    // Tables created before the primary key existed. SQLite cannot add one
    // with ALTER, so a unique index on `id` stands in for it.
    if !columns.is_empty() && columns.iter().all(|(_, pk)| *pk == 0) {
        statements.push(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_sqlt_queue_id ON sqlt_loco_queue(id)"
                .to_string(),
        );
    }
    statements.extend([
        "CREATE INDEX IF NOT EXISTS idx_sqlt_queue_status_run_at ON sqlt_loco_queue(status, run_at)"
            .to_string(),
        // Dequeue order for queued jobs, and the (status, updated_at) scans of
        // the reaper and retention sweeps.
        "CREATE INDEX IF NOT EXISTS idx_sqlt_queue_next ON sqlt_loco_queue(priority DESC, \
         run_at, id) WHERE status IN ('queued', 'ready')"
            .to_string(),
        "CREATE INDEX IF NOT EXISTS idx_sqlt_queue_status_updated_at ON \
         sqlt_loco_queue(status, updated_at)"
            .to_string(),
        // At most one *queued* job per (name, unique_key); see `enqueue_unique`.
        format!(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_sqlt_queue_unique_ready ON \
             sqlt_loco_queue(name, unique_key) WHERE {UNIQUE_QUEUED}"
        ),
    ]);
    statements
}

/// Initialize job tables
///
/// Any number of processes can do this at once: the tables are created in one
/// transaction that holds the write lock from the start.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn initialize_database(pool: &SqlitePool) -> Result<()> {
    let columns: Vec<(String, i64)> = sqlx::query_as(TABLE_COLUMNS).fetch_all(pool).await?;
    if is_set_up(&columns) {
        return Ok(());
    }

    debug!("Initializing job database tables");
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    // Read again under the lock: another process may have been first.
    let columns: Vec<(String, i64)> = sqlx::query_as(TABLE_COLUMNS).fetch_all(&mut *tx).await?;
    if is_set_up(&columns) {
        tx.rollback().await?;
        return Ok(());
    }
    if !columns.is_empty() {
        let duplicate: Option<String> = sqlx::query_scalar(
            "SELECT id FROM sqlt_loco_queue GROUP BY id HAVING COUNT(*) > 1 LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = duplicate {
            return Err(crate::Error::string(&format!(
                "cannot make job ids unique in sqlt_loco_queue: job id '{id}' appears more \
                 than once. Remove the duplicate rows (keep one per id) and start again"
            )));
        }
    }
    for statement in setup_statements(&columns) {
        sqlx::query(AssertSqlSafe(statement))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The current time in the format `run_at` is stored in. `CURRENT_TIMESTAMP` has
/// whole seconds only.
const NOW: &str = "strftime('%Y-%m-%d %H:%M:%f', 'now')";

/// A time as `run_at` stores it, which compares correctly as text with [`NOW`] and
/// with the whole seconds older versions stored. A time to come is rounded up to
/// the millisecond, so that the job never starts early.
fn timestamp(at: DateTime<Utc>) -> String {
    let at = if at > Utc::now() {
        at + chrono::Duration::nanoseconds(999_999)
    } else {
        at
    };
    at.format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

/// Adds a job under the id it already has. A unique job is dropped when its
/// twin is queued.
async fn insert_with_id(conn: &mut sqlx::SqliteConnection, job: &NewJob) -> Result<()> {
    if let Some(key) = &job.unique_key
        && queued_under(&mut *conn, &job.class, key).await?.is_some()
    {
        return Ok(());
    }
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, tags, priority, unique_key, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'ready') ON CONFLICT (name, unique_key) WHERE {UNIQUE_QUEUED} \
         DO NOTHING"
    )))
    .bind(job.id_or_new())
    .bind(&job.args)
    .bind(&job.class)
    .bind(timestamp(job.run_at.unwrap_or_else(Utc::now)))
    .bind(job.tags.as_ref().map(|tags| serde_json::json!(tags)))
    .bind(job.priority.unwrap_or(0))
    .bind(&job.unique_key)
    .execute(conn)
    .await?;
    Ok(())
}

/// The [`Processes`] of a `SQLite` queue.
#[derive(Clone)]
struct SqliteProcesses(SqlitePool);

impl Processes for SqliteProcesses {
    async fn register(&self, id: &str) -> Result<()> {
        sqlx::query(AssertSqlSafe(format!(
            "INSERT INTO sqlt_loco_queue_processes (id, pid, started_at, last_heartbeat_at) \
             VALUES ($1, $2, {NOW}, {NOW})"
        )))
        .bind(id)
        .bind(i64::from(std::process::id()))
        .execute(&self.0)
        .await?;
        Ok(())
    }

    async fn beat(&self, id: &str) -> Result<bool> {
        let updated = sqlx::query(AssertSqlSafe(format!(
            "UPDATE sqlt_loco_queue_processes SET last_heartbeat_at = {NOW} WHERE id = $1"
        )))
        .bind(id)
        .execute(&self.0)
        .await?
        .rows_affected();
        Ok(updated > 0)
    }

    async fn recover(&self, config: &WorkerProcessConfig) -> Result<u64> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        sqlx::query(
            "DELETE FROM sqlt_loco_queue_processes WHERE last_heartbeat_at <= \
             strftime('%Y-%m-%d %H:%M:%f', 'now', $1)",
        )
        .bind(format!("-{} seconds", config.alive_threshold_seconds))
        .execute(&mut *tx)
        .await?;
        let orphans: Vec<(String, i64)> = sqlx::query_as(
            "SELECT id, recoveries FROM sqlt_loco_queue WHERE status IN ('processing', 'running') AND \
             process_id IS NOT NULL AND process_id NOT IN (SELECT id FROM \
             sqlt_loco_queue_processes) ORDER BY id",
        )
        .fetch_all(&mut *tx)
        .await?;
        for (id, recoveries) in &orphans {
            if *recoveries >= i64::from(config.max_recoveries) {
                give_up(&mut tx, id, config.max_recoveries).await?;
            } else {
                release(&mut tx, id, 1).await?;
            }
        }
        tx.commit().await?;
        Ok(orphans.len() as u64)
    }

    async fn deregister(&self, id: &str) -> Result<u64> {
        let mut tx = self.0.begin_with("BEGIN IMMEDIATE").await?;
        let held: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM sqlt_loco_queue WHERE status IN ('processing', 'running') AND process_id = $1 \
             ORDER BY id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        for job in &held {
            release(&mut tx, job, 0).await?;
        }
        sqlx::query("DELETE FROM sqlt_loco_queue_processes WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(held.len() as u64)
    }
}

/// Puts a job its worker did not finish back in the queue, at its old place.
async fn release(conn: &mut SqliteConnection, id: &str, recovered: i64) -> Result<()> {
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE sqlt_loco_queue SET status = CASE WHEN {QUEUED_TWIN} THEN 'cancelled' ELSE \
         'ready' END, process_id = NULL, recoveries = recoveries + $2, updated_at = \
         CURRENT_TIMESTAMP WHERE id = $1 AND status IN ('processing', 'running')"
    )))
    .bind(id)
    .bind(recovered)
    .execute(conn)
    .await?;
    Ok(())
}

/// Fails a job whose workers keep dying.
async fn give_up(conn: &mut SqliteConnection, id: &str, recoveries: u32) -> Result<()> {
    let message = process::gave_up_message(recoveries);
    let failed: Option<(String, Option<String>)> = sqlx::query_as(
        "UPDATE sqlt_loco_queue SET status = 'failed', process_id = NULL, last_error = $2, \
         backtrace = NULL, updated_at = CURRENT_TIMESTAMP, task_data = CASE WHEN \
         json_type(task_data) IN ('object', 'null') THEN json_patch(task_data, $3) ELSE task_data \
         END WHERE id = $1 AND status IN ('processing', 'running') RETURNING name, \
         json_extract(task_data, '$.request_id')",
    )
    .bind(id)
    .bind(&message)
    .bind(serde_json::json!({ "error": message }))
    .fetch_optional(conn)
    .await?;
    if let Some((job, request_id)) = failed {
        tracing::error!(job, job_id = %id, request_id, error = %message, "Job failed");
    }
    Ok(())
}

/// One round of the optional reaper: [`requeue`], except that a job requeued too
/// often already is failed.
async fn reap(pool: &SqlitePool, age_minutes: i64, max_recoveries: u32) -> Result<()> {
    let exhausted: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM sqlt_loco_queue WHERE status IN ('processing', 'running') AND updated_at <= \
         DATETIME('now', '-{age_minutes} minute') AND recoveries >= $1"
    )))
    .bind(i64::from(max_recoveries))
    .fetch_all(pool)
    .await?;
    for id in exhausted {
        give_up(&mut *pool.acquire().await?, &id, max_recoveries).await?;
    }
    requeue(pool, &age_minutes).await
}

/// Predicate of the partial unique index behind `enqueue_unique`. The
/// `ON CONFLICT` target must repeat it verbatim.
const UNIQUE_QUEUED: &str = "status = 'ready' AND unique_key IS NOT NULL";

/// True when another job with this row's name and unique key is queued. The
/// unique index allows only one, so this row cannot become queued too.
const QUEUED_TWIN: &str = "unique_key IS NOT NULL AND EXISTS (SELECT 1 FROM sqlt_loco_queue AS twin \
                           WHERE twin.name = sqlt_loco_queue.name AND twin.unique_key = sqlt_loco_queue.unique_key \
                           AND twin.status IN ('queued', 'ready') AND twin.id <> sqlt_loco_queue.id)";

/// Moves job `id` from `from` back to queued. If a twin with the same unique
/// key is already queued, it moves to `on_twin` instead: the twin will do the
/// work, and requeueing would violate the unique index behind
/// `enqueue_unique`. `run_at: None` keeps the current `run_at` and counts as a
/// recovery from a dead worker. Returns whether the job was queued.
async fn requeue_unless_twin(
    pool: &SqlitePool,
    id: &str,
    from: JobStatus,
    on_twin: JobStatus,
    run_at: Option<DateTime<Utc>>,
    claim: Claim<'_>,
) -> Result<bool> {
    let from = in_list(&[from]);
    let status: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "UPDATE sqlt_loco_queue SET status = CASE WHEN {QUEUED_TWIN} THEN $1 ELSE $2 END, \
         updated_at = CURRENT_TIMESTAMP, run_at = COALESCE($3, run_at), process_id = NULL, \
         recoveries = CASE WHEN $3 IS NULL THEN recoveries + 1 ELSE 0 END \
         WHERE id = $4 AND status IN ({from}) AND ($5 IS NULL OR process_id = $5) \
         RETURNING status"
    )))
    .bind(stored(&on_twin))
    .bind(stored(&JobStatus::Queued))
    .bind(run_at.map(timestamp))
    .bind(id)
    .bind(claim)
    .fetch_optional(pool)
    .await?;
    if status.is_none() && claim.is_some() {
        super::sql::taken_over(&id.to_string());
    }
    let queued = status.as_deref() == Some(stored(&JobStatus::Queued));
    if status.is_some() && !queued {
        debug!(job_id = %id, "A twin with the same unique key is queued; not requeueing");
    }
    Ok(queued)
}

/// The id of the job queued under `key`, by this version or by 1.x.
async fn queued_under<'e>(
    executor: impl sqlx::SqliteExecutor<'e>,
    name: &str,
    key: &str,
) -> Result<Option<JobId>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM sqlt_loco_queue WHERE name = $1 AND unique_key = $2 AND status IN ('queued', \
         'ready') LIMIT 1",
    )
    .bind(name)
    .bind(key)
    .fetch_optional(executor)
    .await?)
}

/// Add a job unless a queued job with the same `name` and `key` exists, and
/// return the ID of the queued job either way. See
/// [`Queue::enqueue_unique`](super::Queue::enqueue_unique).
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn enqueue_unique(
    pool: &SqlitePool,
    name: &str,
    data: JobData,
    tags: Option<Vec<String>>,
    priority: Option<i32>,
    key: &str,
) -> Result<JobId> {
    let tags_json = match &tags {
        Some(tags) => Some(serde_json::to_value(tags)?),
        None => None,
    };
    // The unique index covers the jobs this version queues; those of 1.x are
    // found by the lookup alone. Another process can queue the job after the
    // lookup, and a worker can take it before the next one.
    for _ in 0..3 {
        if let Some(id) = queued_under(pool, name, key).await? {
            debug!(job_id = %id, job_name = %name, key, "Unique job already queued");
            return Ok(id);
        }
        let id = super::new_job_id();
        let inserted: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
            "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, tags, priority, unique_key, \
             status) VALUES ($1, $2, $3, {NOW}, $4, $5, $6, 'ready') ON CONFLICT (name, unique_key) \
             WHERE {UNIQUE_QUEUED} DO NOTHING RETURNING id"
        )))
        .bind(&id)
        .bind(&data)
        .bind(name)
        .bind(&tags_json)
        .bind(priority.unwrap_or(0))
        .bind(key)
        .fetch_optional(pool)
        .await?;
        if let Some(id) = inserted {
            debug!(job_id = %id, job_name = %name, key, "Enqueued unique job");
            return Ok(id);
        }
    }
    Err(crate::Error::string(&format!(
        "could not enqueue unique job `{name}` with key `{key}`"
    )))
}

/// Add a job
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn enqueue(
    pool: &SqlitePool,
    name: &str,
    data: JobData,
    run_at: DateTime<Utc>,
    interval: Option<Duration>,
    tags: Option<Vec<String>>,
    priority: Option<i32>,
) -> Result<JobId> {
    let writer = writer::Writer::default();
    add(pool, &writer, name, data, run_at, interval, tags, priority).await
}

/// [`enqueue`], together with the other calls that `writer` is given to.
#[allow(clippy::too_many_arguments)]
async fn add(
    pool: &SqlitePool,
    writer: &writer::Writer,
    name: &str,
    data: JobData,
    run_at: DateTime<Utc>,
    interval: Option<Duration>,
    tags: Option<Vec<String>>,
    priority: Option<i32>,
) -> Result<JobId> {
    let tags_json = match &tags {
        Some(tags) => Some(serde_json::to_value(tags)?),
        None => None,
    };

    #[allow(clippy::cast_possible_truncation)]
    let interval_ms: Option<i64> = interval.map(|i| i.as_millis() as i64);

    let id = super::new_job_id();
    debug!(job_id = %id, job_name = %name, run_at = %run_at, tags = ?tags, priority = ?priority, "Enqueueing job");
    let row = writer::Row {
        id: id.clone(),
        data,
        name: name.to_string(),
        run_at: timestamp(run_at),
        interval: interval_ms,
        tags: tags_json,
        priority: priority.unwrap_or(0),
    };
    writer.add(pool, row).await?;
    Ok(id)
}

/// Maximum number of jobs per INSERT statement. Each row binds 7 parameters,
/// kept conservatively under `SQLITE_MAX_VARIABLE_NUMBER` (defaults to 32766 on
/// `SQLite` >= 3.32, which `sqlx` bundles). Larger batches are split across
/// multiple statements that all run inside one transaction, so the whole batch
/// is still enqueued atomically regardless of how many chunks it spans.
const ENQUEUE_BATCH_CHUNK_SIZE: usize = 1_000;

/// Enqueue multiple jobs in a single atomic batch.
///
/// Each entry of `jobs` is one job's data paired with its priority (`None`
/// for the default); `tags` apply to every job. The returned IDs are in the
/// same order as `jobs`.
///
/// Every job is inserted inside one transaction: either all of them are
/// enqueued or none are. A failure mid-batch rolls back, so the batch leaves
/// nothing behind and is safe to retry without duplicating jobs.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn enqueue_batch(
    pool: &SqlitePool,
    name: &str,
    jobs: Vec<(JobData, Option<i32>)>,
    tags: Option<Vec<String>>,
) -> Result<Vec<JobId>> {
    if jobs.is_empty() {
        return Ok(Vec::new());
    }

    let run_at = timestamp(Utc::now());
    let tags_json = match &tags {
        Some(tags) => Some(serde_json::to_value(tags)?),
        None => None,
    };
    let mut ids = Vec::with_capacity(jobs.len());

    debug!(count = jobs.len(), job_name = %name, run_at = %run_at, tags = ?tags, "Batch enqueueing jobs");
    let mut tx = pool.begin().await?;
    for chunk in jobs.chunks(ENQUEUE_BATCH_CHUNK_SIZE) {
        let mut query_builder = sqlx::query_builder::QueryBuilder::<sqlx::Sqlite>::new(
            "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, interval, tags, priority, status) ",
        );

        query_builder.push_values(chunk.iter(), |mut b, (data, priority)| {
            let id = super::new_job_id();
            b.push_bind(&id)
                .push_bind(data)
                .push_bind(name)
                .push_bind(&run_at)
                .push_bind(None::<i64>)
                .push_bind(&tags_json)
                .push_bind(priority.unwrap_or(0))
                .push("'ready'");
            ids.push(id);
        });

        query_builder.build().execute(&mut *tx).await?;
    }
    tx.commit().await?;

    Ok(ids)
}

/// The query for the next job of a worker with `worker_tags`, which one bind per tag from `$2` on
/// follow, among the jobs that `also` holds for. It looks for none when `limit` is 0.
fn next_job(worker_tags: &[String], also: &str, limit: &str) -> String {
    // An untagged worker takes only untagged jobs; a tagged one takes any job carrying at least one
    // of its tags.
    let may_take = if worker_tags.is_empty() {
        "tags IS NULL".to_string()
    } else {
        (0..worker_tags.len())
            .map(|i| format!("json_extract(tags, '$') LIKE ${}", i + 2))
            .collect::<Vec<_>>()
            .join(" OR ")
    };
    // Left to itself, the planner takes the index on `(status, run_at)`, and reads and sorts every
    // queued job to find the first.
    format!(
        "SELECT id FROM sqlt_loco_queue INDEXED BY {NEXT_INDEX} \
         WHERE status IN ('queued', 'ready') AND run_at <= {NOW} AND ({may_take}) AND {also} \
         ORDER BY priority DESC, run_at, id LIMIT {limit}"
    )
}

/// The columns of a claimed job.
const CLAIMED: &str =
    "id, name, task_data, 'ready' AS status, run_at, interval, tags, priority, attempts";

/// The statement that claims the next job, with the binds of [`next_job`]. `$1` is the process.
///
/// One statement takes `SQLite`'s write lock before it reads, so two workers are never handed the same
/// job. A process that was taken for dead must not claim jobs: nobody would recover them.
fn claim_statement(worker_tags: &[String]) -> String {
    // An idle worker asks every second. The query for the next job passes every job that is scheduled
    // for later before it finds none, and holds the write lock meanwhile; this one finds out at once.
    let any_is_due = format!(
        "(SELECT EXISTS (SELECT 1 FROM sqlt_loco_queue \
         WHERE status IN ('queued', 'ready') AND run_at <= {NOW}))"
    );
    format!(
        "UPDATE sqlt_loco_queue SET status = '{running}', updated_at = CURRENT_TIMESTAMP, \
         process_id = $1 WHERE id = ({next}) \
         AND ($1 IS NULL OR EXISTS (SELECT 1 FROM sqlt_loco_queue_processes WHERE id = $1)) \
         RETURNING {CLAIMED}",
        running = stored(&JobStatus::Processing),
        next = next_job(worker_tags, "TRUE", &any_is_due),
    )
}

/// The statement that completes a job and claims the next one, with the binds of [`claim_statement`]
/// and then the id of the job. Returns the rows it changed.
fn complete_and_claim_statement(worker_tags: &[String]) -> String {
    let id = format!("${}", worker_tags.len() + 2);
    format!(
        "UPDATE sqlt_loco_queue SET updated_at = CURRENT_TIMESTAMP, \
         status = CASE WHEN id = {id} THEN '{completed}' ELSE '{running}' END, \
         process_id = CASE WHEN id = {id} THEN NULL ELSE $1 END \
         WHERE id IN ({id}, ({next})) AND CASE WHEN id = {id} \
         THEN process_id = $1 AND status IN ('processing', 'running') \
         ELSE EXISTS (SELECT 1 FROM sqlt_loco_queue_processes WHERE id = $1) END \
         RETURNING {CLAIMED}",
        completed = stored(&JobStatus::Completed),
        running = stored(&JobStatus::Processing),
        next = next_job(worker_tags, &format!("id <> {id}"), "1"),
    )
}

/// The tags column is a JSON array; this matches the quoted element as a substring.
fn tag_pattern(tag: &str) -> String {
    format!("%\"{tag}\"%")
}

async fn dequeue(
    client: &SqlitePool,
    worker_tags: &[String],
    claim: Claim<'_>,
) -> Result<Option<Job>> {
    let mut query = sqlx::query(AssertSqlSafe(claim_statement(worker_tags))).bind(claim);
    for tag in worker_tags {
        query = query.bind(tag_pattern(tag));
    }
    // `fetch_all`, because the claim is committed only once the statement has run to its end.
    let Some(row) = query.fetch_all(client).await?.pop() else {
        return Ok(None);
    };
    let job = to_job(&row)?;
    trace!(job_id = %job.id, job_name = %job.name, job_tags = ?job.tags, "Dequeueing job for processing");
    Ok(Some(job))
}

async fn complete_and_dequeue(
    pool: &SqlitePool,
    job: &Job,
    worker_tags: &[String],
    claim: &str,
) -> Result<Option<Job>> {
    trace!(job_id = %job.id, status = "completed", "Marking job as completed");
    let mut query =
        sqlx::query(AssertSqlSafe(complete_and_claim_statement(worker_tags))).bind(claim);
    for tag in worker_tags {
        query = query.bind(tag_pattern(tag));
    }
    let (mut completed, mut next) = (false, None);
    for row in query.bind(&job.id).fetch_all(pool).await? {
        if row.get::<&str, _>("id") == job.id {
            completed = true;
        } else {
            next = Some(row);
        }
    }
    if !completed {
        super::sql::taken_over(&job.id);
    }
    // The job is completed whatever is wrong with the next one.
    match next.as_ref().map(to_job).transpose() {
        Ok(next) => {
            if let Some(next) = &next {
                trace!(job_id = %next.id, job_name = %next.name, job_tags = ?next.tags, "Dequeueing job for processing");
            }
            Ok(next)
        }
        Err(err) => {
            error!(error = %err, "Failed to fetch job from queue");
            Ok(None)
        }
    }
}

async fn complete_job(
    pool: &SqlitePool,
    id: &JobId,
    interval_ms: Option<i64>,
    claim: Claim<'_>,
) -> Result<()> {
    let done = if let Some(interval_ms) = interval_ms {
        let next_run_at = Utc::now() + chrono::Duration::milliseconds(interval_ms);
        trace!(
            job_id = %id,
            status = "queued",
            next_run_at = %next_run_at,
            "Rescheduling recurring job"
        );
        sqlx::query(
            "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, run_at = $2, \
             process_id = NULL, recoveries = 0 WHERE id = $3 AND ($4 IS NULL OR (process_id = $4 \
             AND status IN ('processing', 'running')))",
        )
        .bind(stored(&JobStatus::Queued))
        .bind(timestamp(next_run_at))
        .bind(id)
        .bind(claim)
        .execute(pool)
        .await?
    } else {
        trace!(job_id = %id, status = "completed", "Marking job as completed");
        sqlx::query(
            "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, process_id = \
             NULL WHERE id = $2 AND ($3 IS NULL OR (process_id = $3 AND status IN ('processing', 'running')))",
        )
        .bind(stored(&JobStatus::Completed))
        .bind(id)
        .bind(claim)
        .execute(pool)
        .await?
    };
    if done.rows_affected() == 0 && claim.is_some() {
        super::sql::taken_over(id);
    }
    Ok(())
}

async fn fail_job(
    pool: &SqlitePool,
    id: &JobId,
    error: &crate::Error,
    claim: Claim<'_>,
) -> Result<()> {
    let (msg, _) = super::error_parts(error);
    debug!(job_id = %id, error = %msg, "Marking job as failed");
    let error_json = serde_json::json!({ "error": msg });
    let failed = sqlx::query(
        "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, process_id = \
         NULL, task_data = CASE WHEN json_type(task_data) IN ('object', 'null') THEN \
         json_patch(task_data, $2) ELSE task_data END WHERE id = $3 AND ($4 IS NULL OR \
         (process_id = $4 AND status IN ('processing', 'running')))",
    )
    .bind(stored(&JobStatus::Failed))
    .bind(error_json)
    .bind(id)
    .bind(claim)
    .execute(pool)
    .await?;
    if failed.rows_affected() == 0 && claim.is_some() {
        super::sql::taken_over(id);
    }
    Ok(())
}

/// Cancels jobs in the `sqlt_loco_queue` table by their name.
///
/// This function updates the status of all jobs with the given `name` and a status of
/// [`JobStatus::Queued`] to [`JobStatus::Cancelled`]. The update also sets the `updated_at` timestamp to the
/// current time.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn cancel_jobs_by_name(pool: &SqlitePool, name: &str) -> Result<()> {
    debug!(job_name = %name, "Cancelling queued jobs by name");
    sqlx::query(
        "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP WHERE name = $2 \
         AND status IN ('queued', 'ready')",
    )
    .bind(stored(&JobStatus::Cancelled))
    .bind(name)
    .execute(pool)
    .await?;
    Ok(())
}

/// Clear all jobs
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn clear(pool: &SqlitePool) -> Result<()> {
    sqlx::query("DELETE FROM sqlt_loco_queue")
        .execute(pool)
        .await?;
    Ok(())
}

/// Deletes jobs from the `sqlt_loco_queue` table based on their status.
///
/// This function removes all jobs with a status that matches any of the statuses provided
/// in the `status` argument. The statuses are checked against the `status` column in the
/// database, and any matching rows are deleted.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn clear_by_status(pool: &SqlitePool, status: Vec<JobStatus>) -> Result<()> {
    let status_in = in_list(&status);

    debug!(status = ?status, "Clearing jobs by status");
    sqlx::query(AssertSqlSafe(format!(
        "DELETE FROM sqlt_loco_queue WHERE status IN ({status_in})"
    )))
    .execute(pool)
    .await?;

    Ok(())
}

/// Requeues jobs from [`JobStatus::Processing`] to [`JobStatus::Queued`].
///
/// This function updates the status of all jobs that are currently in the [`JobStatus::Processing`] state
/// to the [`JobStatus::Queued`] state, provided they have been updated more than the specified age (`age_minutes`).
/// The jobs that meet the criteria will have their `updated_at` timestamp set to the current time.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn requeue(pool: &SqlitePool, age_minutes: &i64) -> Result<()> {
    let stale = format!(
        "status IN ('processing', 'running') AND updated_at <= DATETIME('now', '-{age_minutes} minute')"
    );

    debug!(age_minutes = age_minutes, "Requeueing stalled jobs");
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, process_id = NULL, \
         recoveries = recoveries + 1 WHERE {stale} AND unique_key IS NULL"
    )))
    .bind(stored(&JobStatus::Queued))
    .execute(pool)
    .await?;

    // One at a time, so of several stale twins only the first is requeued.
    let unique: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM sqlt_loco_queue WHERE {stale} AND unique_key IS NOT NULL ORDER BY id"
    )))
    .fetch_all(pool)
    .await?;
    for id in unique {
        requeue_unless_twin(
            pool,
            &id,
            JobStatus::Processing,
            JobStatus::Cancelled,
            None,
            None,
        )
        .await?;
    }

    Ok(())
}

/// Moves failed jobs back to [`JobStatus::Queued`], returning how many moved.
///
/// `run_at` is reset to now: a retry is an operator saying "run this again",
/// and a job that failed on a future-dated retry schedule would otherwise sit
/// queued until that time arrives. `requeue` is deliberately separate — it
/// rescues jobs stranded in [`JobStatus::Processing`] by a crashed worker and
/// cannot touch a failed one.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn retry_failed(pool: &SqlitePool, id: Option<&str>) -> Result<u64> {
    // A failed job whose unique key already has a queued twin stays failed:
    // the twin does the same work, and the unique index allows one.
    let now = Some(Utc::now());
    if let Some(id) = id {
        debug!(job_id = %id, "Retrying failed job");
        let id: Option<String> =
            sqlx::query_scalar("SELECT id FROM sqlt_loco_queue WHERE status = $1 AND id = $2")
                .bind(stored(&JobStatus::Failed))
                .bind(id)
                .fetch_optional(pool)
                .await?;
        let Some(id) = id else { return Ok(0) };
        let queued =
            requeue_unless_twin(pool, &id, JobStatus::Failed, JobStatus::Failed, now, None).await?;
        return Ok(u64::from(queued));
    }

    debug!("Retrying every failed job");
    let mut moved = sqlx::query(AssertSqlSafe(format!(
        "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, run_at = {NOW}, \
         recoveries = 0 WHERE status = $2 AND unique_key IS NULL"
    )))
    .bind(stored(&JobStatus::Queued))
    .bind(stored(&JobStatus::Failed))
    .execute(pool)
    .await?
    .rows_affected();
    let unique: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM sqlt_loco_queue WHERE status = $1 AND unique_key IS NOT NULL ORDER BY id",
    )
    .bind(stored(&JobStatus::Failed))
    .fetch_all(pool)
    .await?;
    for id in unique {
        if requeue_unless_twin(pool, &id, JobStatus::Failed, JobStatus::Failed, now, None).await? {
            moved += 1;
        }
    }
    Ok(moved)
}

/// Deletes jobs from the `sqlt_loco_queue` table that are older than a specified number of days.
///
/// This function removes jobs that have a `created_at` timestamp older than the provided
/// number of days. Additionally, if a `status` is provided, only jobs with a status matching
/// one of the provided values will be deleted.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn clear_jobs_older_than(
    pool: &SqlitePool,
    age_days: i64,
    status: Option<&Vec<JobStatus>>,
) -> Result<()> {
    let cutoff_date = Utc::now() - chrono::Duration::days(age_days);
    // Match SQLite's stored `created_at` format (`CURRENT_TIMESTAMP` ->
    // `YYYY-MM-DD HH:MM:SS`). Using RFC3339 (`%+`) here produces a `T` separator and
    // offset, which sorts incorrectly against the stored value in a TEXT comparison.
    let threshold_date = cutoff_date.format("%Y-%m-%d %H:%M:%S").to_string();

    let mut query_builder =
        QueryBuilder::<sqlx::Sqlite>::new("DELETE FROM sqlt_loco_queue WHERE created_at <= ");
    query_builder.push_bind(threshold_date);

    if let Some(status_list) = status
        && !status_list.is_empty()
    {
        let status_in = in_list(status_list);

        query_builder.push(format!(" AND status IN ({status_in})"));
    }

    debug!(age_days = age_days, status = ?status, "Clearing older jobs");
    query_builder.build().execute(pool).await?;
    Ok(())
}

/// Deletes up to `batch` jobs in `status` that finished more than `age_days`
/// days ago, returning how many it deleted.
async fn delete_finished_batch(
    pool: &SqlitePool,
    status: &JobStatus,
    age_days: i64,
    batch: i64,
) -> Result<u64> {
    // Same format as the stored `CURRENT_TIMESTAMP`, so the TEXT comparison
    // sorts correctly.
    let cutoff = (Utc::now() - chrono::Duration::days(age_days))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let result = sqlx::query(
        "DELETE FROM sqlt_loco_queue WHERE id IN (
            SELECT id FROM sqlt_loco_queue WHERE status = $1 AND updated_at < $2 LIMIT $3
        )",
    )
    .bind(stored(status))
    .bind(cutoff)
    .bind(batch)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Runs one retention sweep: deletes finished jobs older than the ages in
/// `config`, a batch at a time. Never touches queued or processing jobs.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn apply_retention(pool: &SqlitePool, config: &RetentionConfig) -> Result<u64> {
    let deleted = super::sql::sweep_retention(config, |status, age_days, batch| async move {
        delete_finished_batch(pool, &status, age_days, batch).await
    })
    .await?;
    if deleted > 0 {
        debug!(deleted, "retention: deleted finished jobs");
    }
    Ok(deleted)
}

/// Ping system
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn ping(pool: &SqlitePool) -> Result<()> {
    trace!("Pinging job queue database");
    sqlx::query("SELECT id FROM sqlt_loco_queue LIMIT 1")
        .execute(pool)
        .await?;
    Ok(())
}

/// Builds the [`SqliteQueue`] provider (pool, registry, run options, token)
/// from config. Factored out of [`create_provider`] so tests can inspect the
/// resulting `run_opts` without needing to downcast the opaque [`Queue`].
async fn build_provider(
    qcfg: &SqliteQueueConfig,
    shutdown_timeout: Duration,
) -> Result<SqliteQueue> {
    debug!(
        num_workers = qcfg.num_workers,
        poll_interval = qcfg.poll_interval_sec,
        "Creating job queue provider"
    );
    process::check(&qcfg.process)?;
    let pool = connect(qcfg).await?;
    let registry = JobRegistry::new();
    let token = CancellationToken::new();
    Ok(SqliteQueue {
        pool,
        wake: registry.wake(),
        registry: Arc::new(tokio::sync::Mutex::new(registry)),
        run_opts: RunOpts {
            num_workers: qcfg.num_workers,
            poll_interval_sec: qcfg.poll_interval_sec,
            reaper: qcfg.reaper.clone(),
            retention: qcfg.retention.clone(),
            process: qcfg.process.clone(),
            shutdown_timeout,
        },
        token,
        writer: writer::Writer::default(),
        ready: tokio::sync::OnceCell::new(),
        #[cfg(loco_db)]
        file: tokio::sync::OnceCell::new(),
        #[cfg(loco_db)]
        apps: SameDatabase::default(),
    })
}

/// Create this provider. `shutdown_timeout` is how long running jobs may take to
/// finish once the worker is told to stop; the app passes its config's
/// `shutdown_timeout`.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn create_provider(
    qcfg: &SqliteQueueConfig,
    shutdown_timeout: Duration,
) -> Result<Queue> {
    Ok(Queue::from_provider(Arc::new(
        build_provider(qcfg, shutdown_timeout).await?,
    )))
}

/// Retrieves a list of jobs from the `sqlt_loco_queue` table in the database.
///
/// This function queries the database for jobs, optionally filtering by their
/// `status`. If a status is provided, only jobs with statuses included in the
/// provided list will be fetched. If no status is provided, all jobs will be
/// returned.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn get_jobs(
    pool: &SqlitePool,
    status: Option<&Vec<JobStatus>>,
    age_days: Option<i64>,
) -> Result<Vec<Job>> {
    let mut query = String::from("SELECT * FROM sqlt_loco_queue WHERE 1 = 1 ");

    if let Some(status) = status {
        let status_in = in_list(status);
        let _ = write!(query, " AND status IN ({status_in})");
    }

    if let Some(age_days) = age_days {
        let cutoff_date = Utc::now() - chrono::Duration::days(age_days);
        // Match SQLite's stored `created_at` format (`YYYY-MM-DD HH:MM:SS`); RFC3339
        // (`%+`) would sort incorrectly against it in a TEXT comparison.
        let threshold_date = cutoff_date.format("%Y-%m-%d %H:%M:%S").to_string();
        let _ = write!(query, " AND created_at <= '{threshold_date}' ");
    }

    debug!(status = ?status, age_days = ?age_days, "Retrieving jobs");
    let rows = sqlx::query(AssertSqlSafe(query)).fetch_all(pool).await?;
    let jobs = rows.iter().filter_map(|row| to_job(row).ok()).collect();
    debug!(job_count = rows.len(), "Retrieved jobs from database");
    Ok(jobs)
}

#[cfg(test)]
mod tests {

    use std::path::Path;

    use chrono::{NaiveDate, NaiveTime, TimeZone};
    use insta::{assert_debug_snapshot, with_settings};
    use serde::Serialize;
    use sqlx::{query_as, FromRow, Pool, Row, Sqlite};
    use tokio::time::sleep;

    use super::*;
    use crate::{jobs::Json, tests_cfg};

    #[derive(Debug, Serialize, FromRow)]
    pub struct TableInfo {
        cid: i32,
        name: String,
        #[sqlx(rename = "type")]
        _type: String,
        notnull: bool,
        dflt_value: Option<String>,
        pk: bool,
    }

    fn reduction() -> &'static [(&'static str, &'static str)] {
        &[
            ("[A-Z0-9]{26}", "<REDACTED>"),
            (
                r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z",
                "<REDACTED>",
            ),
        ]
    }

    async fn init(db_path: &Path) -> Pool<Sqlite> {
        let pool = connect(&config(db_path)).await.unwrap();
        sqlx::query("DROP TABLE IF EXISTS sqlt_loco_queue")
            .execute(&pool)
            .await
            .expect("drop table if exists");

        pool
    }

    fn config(db_path: &Path) -> SqliteQueueConfig {
        SqliteQueueConfig {
            uri: format!(
                "sqlite://{}?mode=rwc",
                db_path.join("sample.sqlite").display()
            ),
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 1,
            min_connections: 1,
            connect_timeout: 500,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: None,
            pragmas: std::collections::BTreeMap::new(),
        }
    }

    async fn get_all_jobs(pool: &SqlitePool) -> Vec<Job> {
        sqlx::query("select * from sqlt_loco_queue")
            .fetch_all(pool)
            .await
            .expect("get jobs")
            .iter()
            .filter_map(|row| to_job(row).ok())
            .collect()
    }

    async fn get_job(pool: &SqlitePool, id: &str) -> Job {
        sqlx::query(AssertSqlSafe(format!(
            "select * from sqlt_loco_queue where id = '{id}'"
        )))
        .fetch_all(pool)
        .await
        .expect("get jobs")
        .first()
        .and_then(|row| to_job(row).ok())
        .expect("job not found")
    }

    #[tokio::test]
    async fn can_initialize_database() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        let table = "sqlt_loco_queue";
        let table_info: Vec<TableInfo> =
            query_as::<_, TableInfo>(AssertSqlSafe(format!("PRAGMA table_info({table})")))
                .fetch_all(&pool)
                .await
                .unwrap();

        assert_debug_snapshot!(table, table_info);
    }

    #[tokio::test]
    async fn can_enqueue() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 0);

        let run_at = Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2023, 1, 15)
                .unwrap()
                .and_time(NaiveTime::from_hms_opt(12, 30, 0).unwrap()),
        );

        let job_data = serde_json::json!({"user_id": 1});
        let tags = Some(vec!["email".to_string(), "notification".to_string()]);
        assert!(enqueue(
            &pool,
            "PasswordChangeNotification",
            job_data,
            run_at,
            None,
            tags,
            None
        )
        .await
        .is_ok());

        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 1);
        with_settings!({
            filters => reduction().iter().map(|&(pattern, replacement)| (pattern, replacement)),
        }, {
            assert_debug_snapshot!(jobs);
        });
    }

    #[tokio::test]
    async fn can_enqueue_batch() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        assert_eq!(get_all_jobs(&pool).await.len(), 0);

        // Mixed per-job priorities: the default (None → 0), a high and a low
        // value. Dequeue order must follow priority, not insertion order.
        let jobs = vec![
            (serde_json::json!({"user_id": 1}), None),
            (serde_json::json!({"user_id": 2}), Some(10)),
            (serde_json::json!({"user_id": 3}), Some(-5)),
        ];
        let ids = enqueue_batch(&pool, "BatchJob", jobs, None)
            .await
            .expect("batch enqueue");
        assert_eq!(ids.len(), 3);
        assert_eq!(get_all_jobs(&pool).await.len(), 3);

        // Returned ids are in input order and carry each job's own priority.
        assert_eq!(get_job(&pool, &ids[0]).await.priority, 0);
        assert_eq!(get_job(&pool, &ids[1]).await.priority, 10);
        assert_eq!(get_job(&pool, &ids[2]).await.priority, -5);

        // Regression guard: run_at must be stored in SQLite's canonical
        // `YYYY-MM-DD HH:MM:SS` format. If it were bound as a raw RFC3339
        // `DateTime<Utc>` (with a `T` separator) the `run_at <= CURRENT_TIMESTAMP`
        // predicate in `dequeue` would never match and this would return None.
        std::thread::sleep(std::time::Duration::from_secs(1));
        for expected_user in [2, 1, 3] {
            let job = dequeue(&pool, &[], None)
                .await
                .expect("dequeue ok")
                .expect("a batched job must be dequeueable (run_at format regression)");
            assert_eq!(
                job.data.get("user_id"),
                Some(&serde_json::json!(expected_user)),
                "batched jobs must be dequeued by priority"
            );
        }

        // Tagged batches bind tags_json for every row; a worker carrying the
        // tag must see them (a tagless worker deliberately does not).
        let tagged = enqueue_batch(
            &pool,
            "BatchJob",
            vec![(serde_json::json!({"user_id": 4}), None)],
            Some(vec!["email".to_string()]),
        )
        .await
        .expect("tagged batch enqueue");
        assert_eq!(tagged.len(), 1);
        std::thread::sleep(std::time::Duration::from_secs(1));
        let dequeued = dequeue(&pool, &["email".to_string()], None)
            .await
            .expect("dequeue ok");
        assert!(
            dequeued.is_some(),
            "a tagged batched job must be dequeueable by a matching worker"
        );
    }

    #[tokio::test]
    async fn can_enqueue_batch_across_chunks() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        assert_eq!(get_all_jobs(&pool).await.len(), 0);

        // Span more than two chunks so the multi-statement path runs inside one
        // transaction. All rows must commit together (atomic batch) and every
        // generated id must be unique.
        let count = ENQUEUE_BATCH_CHUNK_SIZE * 2 + 1;
        let jobs = (0..count)
            .map(|i| (serde_json::json!({ "user_id": i }), None))
            .collect::<Vec<_>>();

        let ids = enqueue_batch(&pool, "BatchJob", jobs, None)
            .await
            .expect("batch enqueue");
        assert_eq!(ids.len(), count);
        assert!(ids.is_sorted(), "jobs of one time run in id order");
        assert_eq!(
            ids.iter().collect::<std::collections::HashSet<_>>().len(),
            count,
            "every batched job id must be unique"
        );
        assert_eq!(get_all_jobs(&pool).await.len(), count);
    }

    #[tokio::test]
    async fn can_dequeue() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 0);

        let run_at = Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2023, 1, 15)
                .unwrap()
                .and_time(NaiveTime::from_hms_opt(12, 30, 0).unwrap()),
        );

        let job_data = serde_json::json!({"user_id": 1});
        assert!(enqueue(
            &pool,
            "PasswordChangeNotification",
            job_data,
            run_at,
            None,
            None,
            None
        )
        .await
        .is_ok());

        let job_before_dequeue = get_all_jobs(&pool)
            .await
            .first()
            .cloned()
            .expect("gets first job");
        assert_eq!(job_before_dequeue.status, JobStatus::Queued);

        std::thread::sleep(std::time::Duration::from_secs(1));

        assert!(dequeue(&pool, &[], None).await.is_ok());

        let job_after_dequeue = get_all_jobs(&pool)
            .await
            .first()
            .cloned()
            .expect("gets first job");

        assert_ne!(job_after_dequeue.updated_at, job_before_dequeue.updated_at);
        with_settings!({
            filters => reduction().iter().map(|&(pattern, replacement)| (pattern, replacement)),
        }, {
            assert_debug_snapshot!(job_after_dequeue);
        });
    }

    #[tokio::test]
    async fn can_complete_job_without_interval() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA99").await;

        assert_eq!(job.status, JobStatus::Queued);
        let run_at_before = job.run_at;
        assert!(complete_job(&pool, &job.id, None, None).await.is_ok());

        let job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA99").await;

        assert_eq!(job.status, JobStatus::Completed);
        // Completing a one-shot job (no interval) must not rewrite `run_at`:
        // it's inert once the job is done.
        assert_eq!(job.run_at, run_at_before);
    }

    #[tokio::test]
    async fn can_complete_job_with_interval() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let before_complete_job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA98").await;
        assert_eq!(before_complete_job.status, JobStatus::Completed);

        std::thread::sleep(std::time::Duration::from_secs(1));

        assert!(complete_job(&pool, &before_complete_job.id, Some(10), None)
            .await
            .is_ok());

        let after_complete_job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA98").await;

        assert_ne!(
            after_complete_job.updated_at,
            before_complete_job.updated_at
        );
        // Rescheduling a recurring job (with an interval) legitimately
        // advances `run_at`.
        assert_ne!(after_complete_job.run_at, before_complete_job.run_at);
        with_settings!({
            filters => reduction().iter().map(|&(pattern, replacement)| (pattern, replacement)),
        }, {
            assert_debug_snapshot!(after_complete_job);
        });
    }

    #[tokio::test]
    async fn can_fail_job() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let before_fail_job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA97").await;

        std::thread::sleep(std::time::Duration::from_secs(1));

        assert!(fail_job(
            &pool,
            &before_fail_job.id,
            &crate::Error::string("some error"),
            None
        )
        .await
        .is_ok());

        let after_fail_job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA97").await;

        assert_ne!(after_fail_job.updated_at, before_fail_job.updated_at);
        with_settings!({
            filters => reduction().iter().map(|&(pattern, replacement)| (pattern, replacement)),
        }, {
            assert_debug_snapshot!(after_fail_job);
        });
    }

    #[tokio::test]
    async fn can_cancel_job_by_name() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let count_cancelled_jobs = get_all_jobs(&pool)
            .await
            .iter()
            .filter(|j| j.status == JobStatus::Cancelled)
            .count();

        assert_eq!(count_cancelled_jobs, 1);

        assert!(cancel_jobs_by_name(&pool, "UserAccountActivation")
            .await
            .is_ok());

        let count_cancelled_jobs = get_all_jobs(&pool)
            .await
            .iter()
            .filter(|j| j.status == JobStatus::Cancelled)
            .count();

        assert_eq!(count_cancelled_jobs, 2);
    }

    #[tokio::test]
    async fn can_clear() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let job_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlt_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_ne!(job_count, 0);

        assert!(clear(&pool).await.is_ok());
        let job_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlt_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(job_count, 0);
    }

    #[tokio::test]
    async fn queue_pool_gets_production_pragmas_and_overrides() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = SqliteQueueConfig {
            min_connections: 2,
            max_connections: 2,
            pragmas: [("synchronous".to_string(), "FULL".to_string())].into(),
            ..config(&tree_fs.root)
        };
        let pool = connect(&qcfg).await.expect("connect");
        let mut held = vec![pool.acquire().await.unwrap(), pool.acquire().await.unwrap()];
        for conn in &mut held {
            let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
                .fetch_one(&mut **conn)
                .await
                .unwrap();
            assert_eq!(mode, "wal");
            for (pragma, expected) in [
                ("synchronous", 2_i64),
                ("busy_timeout", 5000),
                ("foreign_keys", 1),
                ("cache_size", 2000),
            ] {
                let value: i64 = sqlx::query_scalar(AssertSqlSafe(format!("PRAGMA {pragma}")))
                    .fetch_one(&mut **conn)
                    .await
                    .unwrap();
                assert_eq!(value, expected, "PRAGMA {pragma}");
            }
        }
    }

    /// Two workers polling at once must never be handed the same job. This is
    /// the whole reason `dequeue` opens with `BEGIN IMMEDIATE`; under a plain
    /// `BEGIN` both transactions read the same row before either claims it.
    #[tokio::test]
    async fn the_next_job_is_found_through_the_index() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.expect("init database");
        let mail = vec!["mail".to_string()];
        // Whether a job is due is read from another index, that has the scheduled jobs last.
        let due = "idx_sqlt_queue_status_run_at (status=? AND run_at<?)";
        let explain = format!("EXPLAIN QUERY PLAN {}", claim_statement(&[]));
        let plan = sqlx::query(AssertSqlSafe(explain)).fetch_all(&pool).await;
        let plan = plan.unwrap();
        assert!(plan
            .iter()
            .any(|row| row.get::<&str, _>("detail").contains(due)));
        for statement in [
            claim_statement(&[]),
            claim_statement(&mail),
            complete_and_claim_statement(&[]),
            complete_and_claim_statement(&mail),
        ] {
            let explain = format!("EXPLAIN QUERY PLAN {statement}");
            let plan: Vec<String> = sqlx::query(AssertSqlSafe(explain))
                .fetch_all(&pool)
                .await
                .unwrap()
                .iter()
                .map(|row| row.get("detail"))
                .collect();
            let plan = plan.join("\n");
            assert!(plan.contains(NEXT_INDEX), "{plan}");
            assert!(!plan.contains("SCAN sqlt_loco_queue\n"), "{plan}");
            assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        }
    }

    #[tokio::test]
    async fn completing_a_job_claims_the_next_one() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.expect("init database");
        let add = |name: &'static str, tag: Option<&str>| {
            let (pool, tags) = (pool.clone(), tag.map(|tag| vec![tag.to_string()]));
            async move {
                let data = serde_json::json!({});
                enqueue(&pool, name, data, Utc::now(), None, tags, None)
                    .await
                    .unwrap()
            }
        };
        let stored = |id: String| {
            let pool = pool.clone();
            async move {
                sqlx::query_as::<_, (String, Option<String>)>(
                    "SELECT status, process_id FROM sqlt_loco_queue WHERE id = $1",
                )
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let running = |process: &str| ("running".to_string(), Some(process.to_string()));
        SqliteProcesses(pool.clone()).register("me").await.unwrap();
        add("first", None).await;
        add("mail", Some("mail")).await;
        add("second", None).await;
        let first = dequeue(&pool, &[], Some("me")).await.unwrap().unwrap();
        assert_eq!(first.name, "first");

        let next = SqliteDriver::complete_and_dequeue(&pool, &first, &[], Some("me")).await;
        let Ok(Completed::AndClaimed(Some(second))) = next else {
            panic!("{next:?}");
        };
        assert_eq!(second.name, "second");
        assert_eq!(stored(first.id).await, ("completed".to_string(), None));
        assert_eq!(stored(second.id.clone()).await, running("me"));

        // A worker with tags is given a job that carries one of them.
        let tags = ["mail".to_string()];
        let next = SqliteDriver::complete_and_dequeue(&pool, &second, &tags, Some("me")).await;
        let Ok(Completed::AndClaimed(Some(mail))) = next else {
            panic!("{next:?}");
        };
        assert_eq!(mail.name, "mail");

        // A job another worker holds now is left alone.
        sqlx::query("UPDATE sqlt_loco_queue SET process_id = 'other' WHERE id = $1")
            .bind(&mail.id)
            .execute(&pool)
            .await
            .unwrap();
        let next = SqliteDriver::complete_and_dequeue(&pool, &mail, &[], Some("me")).await;
        assert!(matches!(next, Ok(Completed::AndClaimed(None))), "{next:?}");
        assert_eq!(stored(mail.id.clone()).await, running("other"));

        // A process that was taken for dead claims nothing.
        add("third", None).await;
        sqlx::query("DELETE FROM sqlt_loco_queue_processes")
            .execute(&pool)
            .await
            .unwrap();
        let next = SqliteDriver::complete_and_dequeue(&pool, &mail, &[], Some("me")).await;
        assert!(matches!(next, Ok(Completed::AndClaimed(None))), "{next:?}");
    }

    #[tokio::test]
    async fn concurrent_dequeue_never_hands_out_the_same_job() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = SqliteQueueConfig {
            max_connections: 8,
            ..config(&tree_fs.root)
        };
        let pool = connect(&qcfg).await.expect("connect");
        initialize_database(&pool).await.expect("init database");

        const JOBS: usize = 20;
        for i in 0..JOBS {
            enqueue(
                &pool,
                &format!("Job{i}"),
                serde_json::json!({}),
                Utc::now(),
                None,
                None,
                None,
            )
            .await
            .expect("enqueue");
        }

        // More pollers than jobs, so every job is contended and the tail of the
        // run also proves an empty queue stays empty.
        let claimed = futures_util::future::join_all(
            (0..JOBS * 2).map(|_| async { dequeue(&pool, &[], None).await.expect("dequeue") }),
        )
        .await;

        let mut ids: Vec<String> = claimed.into_iter().flatten().map(|j| j.id).collect();
        let handed_out = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(handed_out, JOBS, "every job should be claimed exactly once");
        assert_eq!(ids.len(), handed_out, "a job was handed to two workers");
    }

    #[tokio::test]
    async fn enqueue_at_future_job_is_not_dequeued_until_due() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.expect("init database");

        let provider = SqliteQueue {
            writer: writer::Writer::default(),
            ready: tokio::sync::OnceCell::new(),
            file: tokio::sync::OnceCell::new(),
            apps: SameDatabase::default(),
            pool: pool.clone(),
            wake: process::Wake::default(),
            registry: Arc::new(tokio::sync::Mutex::new(JobRegistry::new())),
            run_opts: RunOpts {
                num_workers: 1,
                poll_interval_sec: 1,
                reaper: None,
                process: crate::config::WorkerProcessConfig::default(),
                shutdown_timeout: std::time::Duration::from_secs(5),
                retention: None,
            },
            token: CancellationToken::new(),
        };

        let due = Utc::now() + chrono::Duration::seconds(2);
        provider
            .enqueue_at(
                "DelayedJob".to_string(),
                None,
                serde_json::json!({}),
                None,
                None,
                due,
            )
            .await
            .expect("enqueue_at");

        assert!(
            dequeue(&pool, &[], None).await.expect("dequeue").is_none(),
            "a job scheduled for the future must not be dequeued early"
        );
        let jobs = get_all_jobs(&pool).await;
        assert_eq!(jobs.len(), 1);
        assert!((jobs[0].run_at - due).num_seconds().abs() <= 1);

        provider
            .enqueue_at(
                "PastJob".to_string(),
                None,
                serde_json::json!({}),
                None,
                None,
                Utc::now() - chrono::Duration::seconds(1),
            )
            .await
            .expect("enqueue_at in the past");
        let job = dequeue(&pool, &[], None).await.expect("dequeue");
        assert_eq!(job.map(|j| j.name), Some("PastJob".to_string()));
    }

    /// `clear` must leave the queue usable. `dangerously_flush` runs it on
    /// every boot, so a `clear` that breaks `dequeue` silently stops the
    /// worker from ever picking up a job.
    #[tokio::test]
    async fn dequeue_still_works_after_clear() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.expect("init database");

        clear(&pool).await.expect("clear");

        enqueue(
            &pool,
            "PostCleanupJob",
            serde_json::json!({}),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .expect("enqueue");

        let job = dequeue(&pool, &[], None).await.expect("dequeue");
        assert_eq!(
            job.map(|j| j.name),
            Some("PostCleanupJob".to_string()),
            "the queue stopped handing out jobs after clear()"
        );
    }

    #[tokio::test]
    async fn can_clear_by_status() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 14);
        assert_eq!(
            jobs.iter()
                .filter(|j| j.status == JobStatus::Completed)
                .count(),
            3
        );
        assert_eq!(
            jobs.iter()
                .filter(|j| j.status == JobStatus::Failed)
                .count(),
            2
        );

        assert!(
            clear_by_status(&pool, vec![JobStatus::Completed, JobStatus::Failed])
                .await
                .is_ok()
        );
        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 9);
        assert_eq!(
            jobs.iter()
                .filter(|j| j.status == JobStatus::Completed)
                .count(),
            0
        );
        assert_eq!(
            jobs.iter()
                .filter(|j| j.status == JobStatus::Failed)
                .count(),
            0
        );
    }

    #[tokio::test]
    async fn can_clear_jobs_older_than() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        sqlx::query(
            r"INSERT INTO sqlt_loco_queue (id, name, task_data, status,run_at, created_at, updated_at) VALUES
            ('job1', 'Test Job 1', '{}', 'queued', CURRENT_TIMESTAMP,DATETIME('now', '-15 days'), CURRENT_TIMESTAMP),
            ('job2', 'Test Job 2', '{}', 'queued', CURRENT_TIMESTAMP, DATETIME('now', '-5 days'), CURRENT_TIMESTAMP),
            ('job3', 'Test Job 3', '{}', 'queued', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(get_all_jobs(&pool).await.len(), 3);
        assert!(clear_jobs_older_than(&pool, 10, None).await.is_ok());
        assert_eq!(get_all_jobs(&pool).await.len(), 2);
    }

    #[tokio::test]
    async fn can_clear_jobs_older_than_with_status() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        sqlx::query(
            r"INSERT INTO sqlt_loco_queue (id, name, task_data, status,run_at, created_at, updated_at) VALUES
            ('job1', 'Test Job 1', '{}', 'completed', CURRENT_TIMESTAMP,DATETIME('now', '-20 days'), CURRENT_TIMESTAMP),
            ('job2', 'Test Job 2', '{}', 'failed', CURRENT_TIMESTAMP,DATETIME('now', '-15 days'), CURRENT_TIMESTAMP),
            ('job3', 'Test Job 3', '{}', 'completed', CURRENT_TIMESTAMP, DATETIME('now', '-5 days'), CURRENT_TIMESTAMP),
            ('job4', 'Test Job 4', '{}', 'cancelled', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(get_all_jobs(&pool).await.len(), 4);
        assert!(clear_jobs_older_than(
            &pool,
            10,
            Some(&vec![JobStatus::Cancelled, JobStatus::Completed])
        )
        .await
        .is_ok());

        assert_eq!(get_all_jobs(&pool).await.len(), 3);
    }

    #[tokio::test]
    async fn can_get_jobs() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        assert!(initialize_database(&pool).await.is_ok());
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Failed]), None)
                .await
                .expect("get jobs")
                .len(),
            2
        );
        assert_eq!(
            get_jobs(
                &pool,
                Some(&vec![JobStatus::Failed, JobStatus::Completed]),
                None
            )
            .await
            .expect("get jobs")
            .len(),
            5
        );
        assert_eq!(
            get_jobs(&pool, None, None).await.expect("get jobs").len(),
            14
        );
    }

    #[tokio::test]
    async fn can_get_jobs_with_age() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        assert!(initialize_database(&pool).await.is_ok());

        sqlx::query(
            r"INSERT INTO sqlt_loco_queue (id, name, task_data, status,run_at, created_at, updated_at) VALUES
            ('job1', 'Test Job 1', '{}', 'completed', CURRENT_TIMESTAMP,DATETIME('now', '-20 days'), CURRENT_TIMESTAMP),
            ('job2', 'Test Job 2', '{}', 'failed', CURRENT_TIMESTAMP,DATETIME('now', '-15 days'), CURRENT_TIMESTAMP),
            ('job3', 'Test Job 3', '{}', 'completed', CURRENT_TIMESTAMP, DATETIME('now', '-5 days'), CURRENT_TIMESTAMP),
            ('job4', 'Test Job 4', '{}', 'cancelled', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            get_jobs(
                &pool,
                Some(&vec![JobStatus::Failed, JobStatus::Completed]),
                Some(10)
            )
            .await
            .expect("get jobs")
            .len(),
            2
        );
    }

    #[tokio::test]
    async fn can_retry_failed_jobs() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        assert!(initialize_database(&pool).await.is_ok());

        sqlx::query(
            r"INSERT INTO sqlt_loco_queue (id, name, task_data, status, run_at, created_at, updated_at) VALUES
             ('failed1', 'Failed Job 1', '{}', 'failed', DATETIME('now', '+1 day'), CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
             ('failed2', 'Failed Job 2', '{}', 'failed', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
             ('stuck', 'Stuck Job', '{}', 'processing', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
             ('done', 'Done Job', '{}', 'completed', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)"
        )
        .execute(&pool)
        .await
        .unwrap();

        // `requeue` is the pre-existing verb and is documented as the recourse
        // for a failed job. It is not: it only touches `processing`.
        requeue(&pool, &0).await.expect("requeue");
        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Failed]), None)
                .await
                .expect("get jobs")
                .len(),
            2,
            "requeue must leave failed jobs alone"
        );

        assert_eq!(
            retry_failed(&pool, Some("failed1")).await.expect("retry"),
            1
        );
        let failed = get_jobs(&pool, Some(&vec![JobStatus::Failed]), None)
            .await
            .expect("get jobs");
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].id, "failed2");

        // `failed1` was scheduled a day out; a retry that left `run_at` alone
        // would queue a job the worker cannot pick up until tomorrow.
        let queued = get_jobs(&pool, Some(&vec![JobStatus::Queued]), None)
            .await
            .expect("get jobs");
        let retried = queued
            .iter()
            .find(|job| job.id == "failed1")
            .expect("the retried job is queued");
        // Tolerance, not sloppiness: `NOW()` is the database's clock, and a
        // containerised Postgres runs ~100ms ahead of the host. The property
        // under test is that `run_at` is no longer a day out, so compare
        // against the schedule it was rescued from rather than against `now`.
        assert!(
            retried.run_at < Utc::now() + chrono::Duration::hours(1),
            "run_at must be reset so the job is immediately runnable, got {}",
            retried.run_at
        );

        assert_eq!(retry_failed(&pool, None).await.expect("retry"), 1);
        assert!(get_jobs(&pool, Some(&vec![JobStatus::Failed]), None)
            .await
            .expect("get jobs")
            .is_empty());

        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Completed]), None)
                .await
                .expect("get jobs")
                .len(),
            1
        );
        assert_eq!(
            retry_failed(&pool, Some("nonexistent"))
                .await
                .expect("retry"),
            0
        );
    }

    #[tokio::test]
    async fn can_requeue() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());
        sqlx::query(
            r"INSERT INTO sqlt_loco_queue (id, name, task_data, status,run_at, created_at, updated_at) VALUES
            ('job1', 'Test Job 1', '{}', 'processing', CURRENT_TIMESTAMP,CURRENT_TIMESTAMP, DATETIME('now', '-20 minute')),
            ('job2', 'Test Job 2', '{}', 'processing', CURRENT_TIMESTAMP,CURRENT_TIMESTAMP, DATETIME('now', '-5 minute')),
            ('job3', 'Test Job 3', '{}', 'completed', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, DATETIME('now', '-5 minute')),
            ('job4', 'Test Job 4', '{}', 'queued', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
            ('job5', 'Test Job 5', '{}', 'processing', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let jobs = get_all_jobs(&pool).await;

        let processing_job_count = jobs
            .iter()
            .filter(|job| job.status == JobStatus::Processing)
            .count();
        let queued_job_count = jobs
            .iter()
            .filter(|job| job.status == JobStatus::Queued)
            .count();

        assert_eq!(processing_job_count, 3);
        assert_eq!(queued_job_count, 1);
        assert!(requeue(&pool, &10).await.is_ok());
        let jobs = get_all_jobs(&pool).await;
        let processing_job_count = jobs
            .iter()
            .filter(|job| job.status == JobStatus::Processing)
            .count();
        let queued_job_count = jobs
            .iter()
            .filter(|job| job.status == JobStatus::Queued)
            .count();

        assert_eq!(processing_job_count, 2);
        assert_eq!(queued_job_count, 2);
    }

    #[tokio::test]
    async fn create_provider_wires_reaper_config() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = SqliteQueueConfig {
            uri: format!(
                "sqlite://{}?mode=rwc",
                tree_fs.root.join("reaper.sqlite").display()
            ),
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 1,
            min_connections: 1,
            connect_timeout: 500,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            process: crate::config::WorkerProcessConfig::default(),
            reaper: Some(crate::config::ReaperConfig {
                age_minutes: 5,
                interval_seconds: 30,
            }),
            retention: None,
            pragmas: std::collections::BTreeMap::new(),
        };

        let provider = build_provider(&qcfg, std::time::Duration::from_secs(5))
            .await
            .expect("build provider");
        let reaper = provider
            .run_opts
            .reaper
            .expect("reaper should be wired from config");
        assert_eq!(reaper.age_minutes, 5);
        assert_eq!(reaper.interval_seconds, 30);
    }

    #[tokio::test]
    async fn create_provider_defaults_reaper_to_none() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = SqliteQueueConfig {
            uri: format!(
                "sqlite://{}?mode=rwc",
                tree_fs.root.join("no_reaper.sqlite").display()
            ),
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 1,
            min_connections: 1,
            connect_timeout: 500,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: None,
            pragmas: std::collections::BTreeMap::new(),
        };

        let provider = build_provider(&qcfg, std::time::Duration::from_secs(5))
            .await
            .expect("build provider");
        assert!(provider.run_opts.reaper.is_none());
    }

    #[tokio::test]
    async fn can_dequeue_with_priority_ordering() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        // Enqueue jobs with different priorities and timestamps.
        // All jobs are in the past so they're ready to be dequeued.
        let base_time = Utc::now() - chrono::Duration::minutes(10);

        // priority 10, later timestamp
        let run_at_1 = base_time + chrono::Duration::minutes(3);
        let job_id_1 = enqueue(
            &pool,
            "Task1",
            serde_json::json!({"task": "low_priority_late"}),
            run_at_1,
            None,
            None,
            Some(10),
        )
        .await
        .expect("enqueue job 1");

        // priority 20, later timestamp (highest priority → first)
        let run_at_2 = base_time + chrono::Duration::minutes(2);
        let job_id_2 = enqueue(
            &pool,
            "Task2",
            serde_json::json!({"task": "high_priority_late"}),
            run_at_2,
            None,
            None,
            Some(20),
        )
        .await
        .expect("enqueue job 2");

        // priority 10, earlier timestamp (same priority, earlier run_at → before job 1)
        let run_at_3 = base_time + chrono::Duration::minutes(1);
        let job_id_3 = enqueue(
            &pool,
            "Task3",
            serde_json::json!({"task": "low_priority_early"}),
            run_at_3,
            None,
            None,
            Some(10),
        )
        .await
        .expect("enqueue job 3");

        // priority 5, earliest timestamp (lowest priority → last)
        let run_at_4 = base_time;
        let job_id_4 = enqueue(
            &pool,
            "Task4",
            serde_json::json!({"task": "lowest_priority_early"}),
            run_at_4,
            None,
            None,
            Some(5),
        )
        .await
        .expect("enqueue job 4");

        // Expected dequeue order: job 2 (prio 20), job 3 (prio 10, earlier),
        // job 1 (prio 10, later), job 4 (prio 5).
        for (expected_id, expected_priority) in [
            (&job_id_2, 20),
            (&job_id_3, 10),
            (&job_id_1, 10),
            (&job_id_4, 5),
        ] {
            let job = dequeue(&pool, &[], None)
                .await
                .expect("dequeue failed")
                .expect("expected a job");
            assert_eq!(&job.id, expected_id);
            assert_eq!(job.priority, expected_priority);
            complete_job(&pool, &job.id, None, None)
                .await
                .expect("Failed to complete job");
        }

        // No more jobs
        let job = dequeue(&pool, &[], None).await.expect("dequeue failed");
        assert!(job.is_none());
    }

    #[tokio::test]
    async fn can_handle_worker_panic() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        let job_data = serde_json::json!(null);
        let job_id = enqueue(&pool, "PanicJob", job_data, Utc::now(), None, None, None)
            .await
            .expect("Failed to enqueue job");

        struct PanicJob;
        impl crate::jobs::Job for PanicJob {
            type Args = Json<()>;
            async fn perform(
                _ctx: &crate::app::AppContext,
                Json(_args): Json<()>,
            ) -> crate::Result<()> {
                panic!("intentional panic for testing");
            }
        }

        let mut registry = JobRegistry::new();
        let handler = crate::bgworker::erase_job::<PanicJob>(
            tests_cfg::app::get_app_context().await,
            crate::bgworker::JobScope::default(),
        );
        assert!(registry
            .insert_handler("PanicJob".to_string(), handler)
            .is_ok());

        // Get the initial job state
        let job = get_job(&pool, &job_id).await;
        assert_eq!(job.status, JobStatus::Queued);

        // Start the worker
        let opts = RunOpts {
            num_workers: 1,
            poll_interval_sec: 1,
            reaper: None,
            retention: None,
            process: WorkerProcessConfig::default(),
            shutdown_timeout: std::time::Duration::from_secs(5),
        };
        let token = CancellationToken::new();
        let handles = registry.run::<SqliteDriver>(&pool, &opts, &token, &[], None);

        // Wait a bit for the worker to process the job
        sleep(Duration::from_secs(1)).await;

        // Stop the worker
        for handle in handles {
            handle.abort();
        }

        // Verify the job is marked as failed
        let failed_job = get_job(&pool, &job_id).await;
        assert_eq!(failed_job.status, JobStatus::Failed);

        // Print and verify the error message stored in job data
        println!("Job data: {:?}", failed_job.data);
        let error_msg = failed_job
            .data
            .as_object()
            .and_then(|obj| obj.get("error"))
            .and_then(|v| v.as_str())
            .expect("Expected error message in job data");
        assert!(
            error_msg.contains("intentional panic for testing"),
            "Error message '{error_msg}' did not contain expected text"
        );
    }

    #[tokio::test]
    async fn can_dequeue_with_tags() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;

        assert!(initialize_database(&pool).await.is_ok());

        // Add a job with email tag
        let run_at = Utc::now() - chrono::Duration::minutes(5); // In the past so it's ready to process
        let job_data = serde_json::json!({"user_id": 1});
        let email_tags = Some(vec!["email".to_string()]);

        // Insert email job
        let email_id = enqueue(
            &pool,
            "EmailNotification",
            job_data.clone(),
            run_at,
            None,
            email_tags,
            None,
        )
        .await
        .expect("Failed to enqueue email job");

        // Insert job with "sms" tag
        let sms_tags = Some(vec!["sms".to_string()]);
        let sms_id = enqueue(
            &pool,
            "SmsNotification",
            job_data.clone(),
            run_at,
            None,
            sms_tags,
            None,
        )
        .await
        .expect("Failed to enqueue sms job");

        // Insert job with multiple tags
        let multi_tags = Some(vec!["email".to_string(), "priority".to_string()]);
        let multi_id = enqueue(
            &pool,
            "PriorityEmail",
            job_data.clone(),
            run_at,
            None,
            multi_tags,
            None,
        )
        .await
        .expect("Failed to enqueue multi-tag job");

        // Insert job with no tags
        let no_tag_id = enqueue(
            &pool,
            "GenericNotification",
            job_data.clone(),
            run_at,
            None,
            None,
            None,
        )
        .await
        .expect("Failed to enqueue untagged job");

        // Verify all jobs are in the database
        let all_jobs = get_all_jobs(&pool).await;
        assert_eq!(all_jobs.len(), 4);

        // 1. Worker with no tags should only get untagged jobs
        let job = dequeue(&pool, &[], None).await.expect("dequeue failed");
        assert!(job.is_some());
        let job = job.unwrap();
        assert_eq!(job.id, no_tag_id);
        assert!(job.tags.is_none());

        // Mark the job as completed to remove it from the queued items
        complete_job(&pool, &job.id, None, None)
            .await
            .expect("Failed to complete job");

        // 2. Worker with "email" tag should get one of the email-tagged jobs
        let job = dequeue(&pool, &["email".to_string()], None)
            .await
            .expect("dequeue failed");
        assert!(job.is_some());
        let job = job.unwrap();
        assert!(
            job.id == email_id || job.id == multi_id,
            "Expected either email job or multi-tag job"
        );
        assert!(job.tags.is_some());
        assert!(job.tags.as_ref().unwrap().contains(&"email".to_string()));

        // Mark the job as completed
        complete_job(&pool, &job.id, None, None)
            .await
            .expect("Failed to complete job");

        // 3. Worker with "email" tag should get the remaining email job
        let job = dequeue(&pool, &["email".to_string()], None)
            .await
            .expect("dequeue failed");
        assert!(job.is_some());
        let job = job.unwrap();
        assert!(
            job.id == email_id || job.id == multi_id,
            "Expected either email job or multi-tag job"
        );
        assert!(job.tags.is_some());
        assert!(job.tags.as_ref().unwrap().contains(&"email".to_string()));

        // Mark the job as completed
        complete_job(&pool, &job.id, None, None)
            .await
            .expect("Failed to complete job");

        // 4. Worker with "sms" tag should get the sms job
        let job = dequeue(&pool, &["sms".to_string()], None)
            .await
            .expect("dequeue failed");
        assert!(job.is_some());
        let job = job.unwrap();
        assert_eq!(job.id, sms_id);
        assert!(job.tags.is_some());
        assert_eq!(job.tags.as_ref().unwrap(), &vec!["sms".to_string()]);

        // Mark the job as completed
        complete_job(&pool, &job.id, None, None)
            .await
            .expect("Failed to complete job");

        // 5. No more jobs should be available
        let job = dequeue(&pool, &["email".to_string()], None)
            .await
            .expect("dequeue failed");
        assert!(job.is_none());

        // 6. No more jobs should be available for untagged worker
        let job = dequeue(&pool, &[], None).await.expect("dequeue failed");
        assert!(job.is_none());
    }

    async fn fresh_queue() -> (tree_fs::Tree, SqlitePool) {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.expect("init queue tables");
        (tree_fs, pool)
    }

    async fn attempts(pool: &SqlitePool, id: &str) -> i64 {
        sqlx::query_scalar("SELECT attempts FROM sqlt_loco_queue WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn enqueue_unique_returns_the_queued_job_for_a_repeated_key() {
        let (_tree, pool) = fresh_queue().await;
        let data = serde_json::json!({"account": 42});

        let first = enqueue_unique(&pool, "Sync", data.clone(), None, None, "account:42")
            .await
            .unwrap();
        let second = enqueue_unique(&pool, "Sync", data.clone(), None, None, "account:42")
            .await
            .unwrap();
        let other_key = enqueue_unique(&pool, "Sync", data.clone(), None, None, "account:7")
            .await
            .unwrap();
        let other_worker = enqueue_unique(&pool, "Audit", data, None, None, "account:42")
            .await
            .unwrap();

        assert_eq!(first, second);
        assert_ne!(first, other_key);
        assert_ne!(first, other_worker);
        assert_eq!(get_all_jobs(&pool).await.len(), 3);
    }

    #[tokio::test]
    async fn enqueue_unique_adds_a_new_job_once_the_queued_one_is_running() {
        let (_tree, pool) = fresh_queue().await;
        let data = serde_json::json!(null);

        let first = enqueue_unique(&pool, "Sync", data.clone(), None, None, "k")
            .await
            .unwrap();
        let running = dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");
        assert_eq!(running.id, first);

        let second = enqueue_unique(&pool, "Sync", data.clone(), None, None, "k")
            .await
            .unwrap();
        assert_ne!(first, second);
        let third = enqueue_unique(&pool, "Sync", data, None, None, "k")
            .await
            .unwrap();
        assert_eq!(second, third);
    }

    async fn status_of(pool: &SqlitePool, id: &str) -> String {
        let stored: String = sqlx::query_scalar("SELECT status FROM sqlt_loco_queue WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
        super::super::sql::parse_status(&stored)
            .unwrap()
            .to_string()
    }

    /// A running unique job (`first`) plus a queued twin with the same key.
    async fn running_job_with_queued_twin(pool: &SqlitePool) -> (String, String) {
        let first = enqueue_unique(pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        let running = dequeue(pool, &[], None).await.unwrap().expect("job is due");
        assert_eq!(running.id, first);
        let twin = enqueue_unique(pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        (first, twin)
    }

    async fn age_every_job(pool: &SqlitePool) {
        sqlx::query("UPDATE sqlt_loco_queue SET updated_at = DATETIME('now', '-1 hour')")
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn retrying_a_unique_job_with_a_queued_twin_cancels_it() {
        let (_tree, pool) = fresh_queue().await;
        let (first, twin) = running_job_with_queued_twin(&pool).await;

        SqliteDriver::retry_job(&pool, &first, Utc::now(), None)
            .await
            .expect("retry must not hit the unique index");

        assert_eq!(status_of(&pool, &first).await, "cancelled");
        assert_eq!(status_of(&pool, &twin).await, "queued");
    }

    #[tokio::test]
    async fn retrying_a_unique_job_without_a_twin_requeues_it() {
        let (_tree, pool) = fresh_queue().await;
        let first = enqueue_unique(&pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");

        SqliteDriver::retry_job(&pool, &first, Utc::now(), None)
            .await
            .unwrap();

        assert_eq!(status_of(&pool, &first).await, "queued");
    }

    #[tokio::test]
    async fn reaping_a_stale_unique_job_with_a_queued_twin_cancels_only_it() {
        let (_tree, pool) = fresh_queue().await;
        let (first, twin) = running_job_with_queued_twin(&pool).await;
        let plain = enqueue(
            &pool,
            "Plain",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        sqlx::query("UPDATE sqlt_loco_queue SET status = $1 WHERE id = $2")
            .bind(JobStatus::Processing.to_string())
            .bind(&plain)
            .execute(&pool)
            .await
            .unwrap();
        age_every_job(&pool).await;

        requeue(&pool, &1)
            .await
            .expect("one twin must not block the reaper");

        assert_eq!(status_of(&pool, &first).await, "cancelled");
        assert_eq!(status_of(&pool, &twin).await, "queued");
        assert_eq!(status_of(&pool, &plain).await, "queued");
    }

    #[tokio::test]
    async fn reaping_stale_unique_twins_requeues_one() {
        let (_tree, pool) = fresh_queue().await;
        let (first, twin) = running_job_with_queued_twin(&pool).await;
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("twin is due");
        age_every_job(&pool).await;

        requeue(&pool, &1).await.unwrap();

        let mut statuses = vec![
            status_of(&pool, &first).await,
            status_of(&pool, &twin).await,
        ];
        statuses.sort();
        assert_eq!(statuses, vec!["cancelled", "queued"]);
    }

    #[tokio::test]
    async fn retry_failed_skips_a_unique_job_whose_twin_is_queued() {
        let (_tree, pool) = fresh_queue().await;
        let (first, twin) = running_job_with_queued_twin(&pool).await;
        fail_job(&pool, &first, &crate::Error::string("boom"), None)
            .await
            .unwrap();

        assert_eq!(retry_failed(&pool, None).await.unwrap(), 0);
        assert_eq!(retry_failed(&pool, Some(&first)).await.unwrap(), 0);
        assert_eq!(status_of(&pool, &first).await, "failed");

        sqlx::query("DELETE FROM sqlt_loco_queue WHERE id = $1")
            .bind(&twin)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(retry_failed(&pool, Some(&first)).await.unwrap(), 1);
        assert_eq!(status_of(&pool, &first).await, "queued");
    }

    #[tokio::test]
    async fn plain_enqueue_is_never_deduplicated() {
        let (_tree, pool) = fresh_queue().await;
        for _ in 0..2 {
            enqueue(
                &pool,
                "Sync",
                serde_json::json!({"n": 1}),
                Utc::now(),
                None,
                None,
                None,
            )
            .await
            .unwrap();
        }
        assert_eq!(get_all_jobs(&pool).await.len(), 2);
    }

    #[tokio::test]
    async fn initialize_database_upgrades_a_table_from_before_retries() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let pool = init(&tree_fs.root).await;
        sqlx::query(
            "CREATE TABLE sqlt_loco_queue (id TEXT NOT NULL, name TEXT NOT NULL, task_data JSON \
             NOT NULL, status TEXT NOT NULL DEFAULT 'queued', run_at TIMESTAMP NOT NULL, \
             interval INTEGER, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, \
             updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, tags JSON, priority \
             INTEGER NOT NULL DEFAULT 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let old = enqueue(
            &pool,
            "Old",
            serde_json::json!(1),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();

        initialize_database(&pool).await.unwrap();
        initialize_database(&pool).await.unwrap();

        assert_eq!(attempts(&pool, &old).await, 0);
        let a = enqueue_unique(&pool, "Old", serde_json::json!(1), None, None, "k").await;
        let b = enqueue_unique(&pool, "Old", serde_json::json!(1), None, None, "k").await;
        assert_eq!(a.unwrap(), b.unwrap());
    }

    fn retrying(max_retries: u32, backoff: Duration) -> RetryPolicy {
        RetryPolicy {
            max_retries,
            backoff,
        }
    }

    /// Fails its first `fail_first` runs, then succeeds, counting every run.
    struct Flaky {
        fail_first: usize,
        runs: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl crate::jobs::Job for Flaky {
        type Args = Json<()>;
        async fn perform(ctx: &crate::app::AppContext, Json(()): Json<()>) -> crate::Result<()> {
            let flaky = ctx.shared_store.get_ref::<Self>().unwrap();
            let run = flaky.runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if run < flaky.fail_first {
                Err(crate::Error::string("flaky failure"))
            } else {
                Ok(())
            }
        }
    }

    async fn registry_with(flaky: Flaky, policy: Option<RetryPolicy>) -> JobRegistry {
        let ctx = tests_cfg::app::get_app_context().await;
        ctx.shared_store.insert(flaky);
        let mut registry = JobRegistry::new();
        registry
            .insert_handler(
                "Flaky".to_string(),
                crate::bgworker::erase_job::<Flaky>(ctx, crate::bgworker::JobScope::default()),
            )
            .unwrap();
        if let Some(policy) = policy {
            registry
                .set_retry_policy("Flaky".to_string(), policy)
                .unwrap();
        }
        registry
    }

    async fn run_for(registry: &JobRegistry, pool: &SqlitePool, wait: Duration) {
        let opts = RunOpts {
            num_workers: 1,
            poll_interval_sec: 1,
            reaper: None,
            retention: None,
            process: WorkerProcessConfig::default(),
            shutdown_timeout: std::time::Duration::from_secs(5),
        };
        let token = CancellationToken::new();
        let handles = registry.run::<SqliteDriver>(pool, &opts, &token, &[], None);
        sleep(wait).await;
        for handle in handles {
            handle.abort();
        }
    }

    #[tokio::test]
    async fn an_error_that_no_retry_can_help_fails_the_job_at_once() {
        struct Refused;
        impl crate::jobs::Job for Refused {
            type Args = Json<()>;
            async fn perform(_: &crate::app::AppContext, _: Json<()>) -> crate::Result<()> {
                let refused = crate::bgworker::Permanent("answered 404".to_string());
                Err(crate::Error::wrap(refused))
            }
        }

        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Refused",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let ctx = tests_cfg::app::get_app_context().await;
        let mut registry = JobRegistry::new();
        let run = crate::bgworker::erase_job::<Refused>(ctx, crate::bgworker::JobScope::default());
        registry.insert_handler("Refused".to_string(), run).unwrap();
        registry
            .set_retry_policy("Refused".to_string(), retrying(5, Duration::ZERO))
            .unwrap();

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Failed);
        assert_eq!(attempts(&pool, &id).await, 1);
    }

    #[tokio::test]
    async fn a_failing_job_runs_max_retries_more_times_then_fails() {
        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Flaky",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let flaky = Flaky {
            fail_first: usize::MAX,
            runs: runs.clone(),
        };
        let registry = registry_with(flaky, Some(retrying(2, Duration::ZERO))).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Failed);
        assert_eq!(attempts(&pool, &id).await, 3);
    }

    #[tokio::test]
    async fn a_job_that_succeeds_on_retry_completes() {
        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Flaky",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let flaky = Flaky {
            fail_first: 1,
            runs: runs.clone(),
        };
        let registry = registry_with(flaky, Some(retrying(3, Duration::ZERO))).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Completed);
    }

    #[tokio::test]
    async fn a_retry_waits_for_its_backoff() {
        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Flaky",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let flaky = Flaky {
            fail_first: usize::MAX,
            runs: runs.clone(),
        };
        let registry = registry_with(flaky, Some(retrying(5, Duration::from_secs(3600)))).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 1);
        let job = get_job(&pool, &id).await;
        assert_eq!(job.status, JobStatus::Queued);
        assert!(
            job.run_at > Utc::now() + chrono::Duration::minutes(50),
            "{}",
            job.run_at
        );
    }

    #[tokio::test]
    async fn without_a_retry_policy_the_first_failure_is_final() {
        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Flaky",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let flaky = Flaky {
            fail_first: usize::MAX,
            runs: runs.clone(),
        };
        let registry = registry_with(flaky, None).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Failed);
    }

    #[tokio::test]
    async fn a_running_job_heartbeats_so_the_reaper_skips_it() {
        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Slow",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");
        // Pretend the job was picked up an hour ago.
        age_an_hour(&pool).await;

        let result = crate::bgworker::sql::run_with_heartbeat::<SqliteDriver>(
            &pool,
            &id,
            Some(Duration::from_millis(100)),
            async {
                sleep(Duration::from_millis(350)).await;
                Ok(())
            },
        )
        .await;
        assert!(result.is_ok());

        requeue(&pool, &30).await.unwrap();
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Processing);
    }

    #[tokio::test]
    async fn the_reaper_requeues_a_job_without_heartbeats() {
        let (_tree, pool) = fresh_queue().await;
        let id = enqueue(
            &pool,
            "Slow",
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap();
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");
        age_an_hour(&pool).await;

        requeue(&pool, &30).await.unwrap();
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Queued);
    }

    async fn age_an_hour(pool: &SqlitePool) {
        sqlx::query("UPDATE sqlt_loco_queue SET updated_at = DATETIME('now', '-60 minute')")
            .execute(pool)
            .await
            .unwrap();
    }

    const OLD_TABLE: &str = "CREATE TABLE sqlt_loco_queue (id TEXT NOT NULL, name TEXT NOT NULL, \
        task_data JSON NOT NULL, status TEXT NOT NULL DEFAULT 'queued', run_at TIMESTAMP NOT \
        NULL, interval INTEGER, created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, \
        updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, tags JSON, priority INTEGER \
        NOT NULL DEFAULT 0)";

    async fn index_names(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'sqlt_loco_queue' \
             ORDER BY 1",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn setup_creates_the_primary_key_and_indexes_and_is_idempotent() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.unwrap();
        initialize_database(&pool).await.unwrap();

        let pk: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('sqlt_loco_queue') WHERE pk > 0)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(pk);
        let names = index_names(&pool).await;
        for expected in [
            "idx_sqlt_queue_next",
            "idx_sqlt_queue_status_updated_at",
            "idx_sqlt_queue_unique_ready",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "missing {expected}: {names:?}"
            );
        }
    }

    #[tokio::test]
    async fn setup_makes_ids_unique_on_an_existing_table() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        sqlx::query(OLD_TABLE).execute(&pool).await.unwrap();
        insert_job(&pool, "a", JobStatus::Queued, 0).await;

        initialize_database(&pool).await.unwrap();
        initialize_database(&pool).await.unwrap();

        assert!(index_names(&pool)
            .await
            .contains(&"idx_sqlt_queue_id".to_string()));
        let dup = sqlx::query(
            "INSERT INTO sqlt_loco_queue (id, name, task_data, run_at) VALUES ('a', 'A', '{}', \
             CURRENT_TIMESTAMP)",
        )
        .execute(&pool)
        .await;
        assert!(dup.is_err(), "duplicate id must be rejected");
    }

    #[tokio::test]
    async fn setup_adds_the_indexes_to_a_table_that_has_every_column() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.unwrap();
        for index in ["idx_sqlt_queue_next", "idx_sqlt_queue_unique_ready"] {
            sqlx::query(AssertSqlSafe(format!("DROP INDEX {index}")))
                .execute(&pool)
                .await
                .unwrap();
        }

        initialize_database(&pool).await.unwrap();

        let names = index_names(&pool).await;
        for index in ["idx_sqlt_queue_next", "idx_sqlt_queue_unique_ready"] {
            assert!(names.iter().any(|name| name == index), "{names:?}");
        }
    }

    #[tokio::test]
    async fn setup_fails_clearly_on_duplicate_ids() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        sqlx::query(OLD_TABLE).execute(&pool).await.unwrap();
        insert_job(&pool, "dup", JobStatus::Queued, 0).await;
        insert_job(&pool, "dup", JobStatus::Queued, 0).await;

        let err = initialize_database(&pool).await.unwrap_err().to_string();
        assert!(err.contains("'dup' appears more than once"), "{err}");
    }

    async fn insert_job(pool: &SqlitePool, id: &str, status: JobStatus, age_days: i64) {
        sqlx::query(AssertSqlSafe(format!(
            "INSERT INTO sqlt_loco_queue (id, name, task_data, status, run_at, updated_at) VALUES \
             ('{id}', 'J', '{{}}', '{status}', CURRENT_TIMESTAMP, DATETIME('now', '-{age_days} \
             day'))"
        )))
        .execute(pool)
        .await
        .unwrap();
    }

    async fn remaining_ids(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar("SELECT id FROM sqlt_loco_queue ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn retention_deletes_only_old_finished_jobs_with_an_age() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.unwrap();
        insert_job(&pool, "completed_old", JobStatus::Completed, 10).await;
        insert_job(&pool, "completed_new", JobStatus::Completed, 1).await;
        insert_job(&pool, "cancelled_old", JobStatus::Cancelled, 10).await;
        insert_job(&pool, "failed_old", JobStatus::Failed, 10).await;
        insert_job(&pool, "queued_old", JobStatus::Queued, 100).await;
        insert_job(&pool, "processing_old", JobStatus::Processing, 100).await;

        let config = RetentionConfig {
            completed_days: Some(7),
            cancelled_days: Some(7),
            failed_days: None,
            interval_seconds: 3600,
        };
        let deleted = apply_retention(&pool, &config).await.unwrap();

        assert_eq!(deleted, 2);
        assert_eq!(
            remaining_ids(&pool).await,
            [
                "completed_new",
                "failed_old",
                "processing_old",
                "queued_old"
            ]
        );
    }

    #[tokio::test]
    async fn retention_without_ages_deletes_nothing() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.unwrap();
        insert_job(&pool, "completed_old", JobStatus::Completed, 1000).await;
        let deleted = apply_retention(&pool, &RetentionConfig::default())
            .await
            .unwrap();
        assert_eq!(deleted, 0);
        assert_eq!(remaining_ids(&pool).await, ["completed_old"]);
    }

    #[tokio::test]
    async fn retention_loops_over_batches() {
        let tree_fs = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let pool = init(&tree_fs.root).await;
        initialize_database(&pool).await.unwrap();
        sqlx::query(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2500) \
             INSERT INTO sqlt_loco_queue (id, name, task_data, status, run_at, updated_at) SELECT \
             'job' || i, 'J', '{}', 'completed', CURRENT_TIMESTAMP, DATETIME('now', '-30 day') \
             FROM n",
        )
        .execute(&pool)
        .await
        .unwrap();
        let config = RetentionConfig {
            completed_days: Some(7),
            ..RetentionConfig::default()
        };
        assert_eq!(apply_retention(&pool, &config).await.unwrap(), 2500);
        assert!(remaining_ids(&pool).await.is_empty());
    }
}
