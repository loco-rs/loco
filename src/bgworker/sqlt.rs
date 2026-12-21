/// `SQLite` based background job queue provider
use std::time::Duration;

use super::sql::insert_on_queue;
pub use super::sql::{Job, JobData, JobId, JobRegistry, RunOpts};
use super::{
    sql::{to_job, Driver},
    JobHandler, JobQuery, JobStatus, Queue, QueueProvider, RetryPolicy,
};
use crate::{
    config::{RetentionConfig, SqliteQueueConfig},
    Result,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
pub use sqlx::SqlitePool;
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteRow},
    AssertSqlSafe, ConnectOptions, QueryBuilder,
};
use std::fmt::Write;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, trace};
use ulid::Ulid;

/// [`Driver`] implementation delegating to the `SQLite`-specific
/// `dequeue`/`complete_job`/`fail_job` free functions below.
pub struct SqliteDriver;

impl Driver for SqliteDriver {
    type Pool = SqlitePool;

    fn idle_count(pool: &Self::Pool) -> usize {
        pool.num_idle()
    }

    async fn dequeue(pool: &Self::Pool, tags: &[String]) -> crate::Result<Option<Job>> {
        dequeue(pool, tags).await
    }

    async fn complete_job(
        pool: &Self::Pool,
        id: &JobId,
        interval: Option<i64>,
    ) -> crate::Result<()> {
        complete_job(pool, id, interval).await
    }

    async fn fail_job(pool: &Self::Pool, id: &JobId, error: &crate::Error) -> crate::Result<()> {
        fail_job(pool, id, error).await
    }

    async fn record_attempt(
        pool: &Self::Pool,
        id: &JobId,
        error: &crate::Error,
    ) -> crate::Result<u32> {
        let (message, backtrace) = super::error_parts(error);
        let attempts: i64 = sqlx::query_scalar(
            "UPDATE sqlt_loco_queue SET attempts = attempts + 1, last_error = $2, backtrace = $3 \
             WHERE id = $1 RETURNING attempts",
        )
        .bind(id)
        .bind(message)
        .bind(backtrace)
        .fetch_one(pool)
        .await?;
        Ok(u32::try_from(attempts).unwrap_or(u32::MAX))
    }

    async fn retry_job(pool: &Self::Pool, id: &JobId, run_at: DateTime<Utc>) -> crate::Result<()> {
        requeue_unless_twin(
            pool,
            id,
            JobStatus::Processing,
            JobStatus::Cancelled,
            Some(run_at),
        )
        .await?;
        Ok(())
    }

    async fn heartbeat(pool: &Self::Pool, id: &JobId) -> crate::Result<()> {
        sqlx::query(
            "UPDATE sqlt_loco_queue SET updated_at = CURRENT_TIMESTAMP WHERE id = $1 AND status = $2",
        )
        .bind(id)
        .bind(JobStatus::Processing.to_string())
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
}

#[async_trait]
impl QueueProvider for SqliteQueue {
    async fn enqueue(
        &self,
        class: String,
        queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
    ) -> Result<Option<String>> {
        self.enqueue_at(class, queue, args, tags, priority, chrono::Utc::now())
            .await
    }

    async fn enqueue_batch(
        &self,
        class: String,
        queue: Option<String>,
        jobs: Vec<(serde_json::Value, Option<i32>)>,
        tags: Option<Vec<String>>,
    ) -> Result<Vec<JobId>> {
        insert_on_queue(queue, |queue| {
            let (class, jobs, tags) = (&class, jobs.clone(), tags.clone());
            async move { enqueue_batch_on(queue.as_deref(), &self.pool, class, jobs, tags).await }
        })
        .await
    }

    async fn enqueue_at(
        &self,
        class: String,
        queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        let id = insert_on_queue(queue, |queue| {
            let (class, args, tags) = (&class, args.clone(), tags.clone());
            async move {
                enqueue_on(
                    queue.as_deref(),
                    &self.pool,
                    class,
                    args,
                    run_at,
                    None,
                    tags,
                    priority,
                )
                .await
            }
        })
        .await?;
        Ok(Some(id))
    }

    async fn enqueue_unique(
        &self,
        class: String,
        queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        key: String,
    ) -> Result<Option<String>> {
        let id = insert_on_queue(queue, |queue| {
            let (class, args, tags, key) = (&class, args.clone(), tags.clone(), &key);
            async move {
                enqueue_unique_on(
                    queue.as_deref(),
                    &self.pool,
                    class,
                    args,
                    tags,
                    priority,
                    key,
                )
                .await
            }
        })
        .await?;
        Ok(Some(id))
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
            tokio::spawn(async move {
                let interval = std::time::Duration::from_secs(reaper.interval_seconds);
                loop {
                    tokio::select! {
                        () = token.cancelled() => break,
                        () = tokio::time::sleep(interval) => {
                            if let Err(err) = requeue(&pool, &reaper.age_minutes).await {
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
        let handles = self.registry.lock().await.run::<SqliteDriver>(
            &self.pool,
            &self.run_opts,
            &self.token.clone(),
            &tags,
        );
        super::process_worker_handles(handles).await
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

    async fn find_jobs(&self, query: &JobQuery) -> Result<Vec<Job>> {
        find_jobs(&self.pool, query).await
    }

    async fn find_job(&self, id: &str) -> Result<Option<Job>> {
        find_job(&self.pool, id).await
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
    let mut conn_opts: SqliteConnectOptions = cfg.uri.parse()?;
    crate::sqlite_pragmas::validate(&cfg.pragmas)?;
    conn_opts = crate::sqlite_pragmas::apply(conn_opts, &cfg.uri, &cfg.pragmas);
    if !cfg.enable_logging {
        conn_opts = conn_opts.disable_statement_logging();
    }
    let pool = SqlitePoolOptions::new()
        .min_connections(cfg.min_connections)
        .max_connections(cfg.max_connections)
        .idle_timeout(Duration::from_millis(cfg.idle_timeout))
        .acquire_timeout(Duration::from_millis(
            cfg.connect_timeout
                .saturating_add(crate::sqlite_pragmas::open_budget_ms(&cfg.pragmas)),
        ))
        .connect_with(conn_opts)
        .await?;
    Ok(pool)
}

/// Initialize job tables
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn initialize_database(pool: &SqlitePool) -> Result<()> {
    debug!("Initializing job database tables");
    sqlx::query(AssertSqlSafe(format!(r"
            CREATE TABLE IF NOT EXISTS sqlt_loco_queue (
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
            );

            CREATE INDEX IF NOT EXISTS idx_sqlt_queue_status_run_at ON sqlt_loco_queue(status, run_at);

            DROP TABLE IF EXISTS sqlt_loco_queue_lock;
            ", JobStatus::Queued),
    ))
    .execute(pool)
    .await?;

    // Auto-migrate: add the priority column to pre-existing databases.
    let priority_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM pragma_table_info('sqlt_loco_queue')
            WHERE name = 'priority'
        )",
    )
    .fetch_one(pool)
    .await?;
    if !priority_exists {
        debug!("Adding priority column to existing sqlt_loco_queue table");
        sqlx::query("ALTER TABLE sqlt_loco_queue ADD COLUMN priority INTEGER NOT NULL DEFAULT 0")
            .execute(pool)
            .await?;
    }

    // Tables created before the primary key existed. SQLite cannot add one
    // with ALTER, so a unique index on `id` stands in for it.
    let has_primary_key: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('sqlt_loco_queue') WHERE pk > 0)",
    )
    .fetch_one(pool)
    .await?;
    if !has_primary_key {
        let duplicate: Option<String> = sqlx::query_scalar(
            "SELECT id FROM sqlt_loco_queue GROUP BY id HAVING COUNT(*) > 1 LIMIT 1",
        )
        .fetch_optional(pool)
        .await?;
        if let Some(id) = duplicate {
            return Err(crate::Error::string(&format!(
                "cannot make job ids unique in sqlt_loco_queue: job id '{id}' appears more \
                 than once. Remove the duplicate rows (keep one per id) and start again"
            )));
        }
        sqlx::query("CREATE UNIQUE INDEX IF NOT EXISTS idx_sqlt_queue_id ON sqlt_loco_queue(id)")
            .execute(pool)
            .await?;
    }

    // Columns added after the first release, on new and existing tables
    // alike. SQLite has no `ADD COLUMN IF NOT EXISTS`.
    for (column, definition) in [
        ("attempts", "INTEGER NOT NULL DEFAULT 0"),
        ("unique_key", "TEXT"),
        ("queue", "TEXT"),
        ("last_error", "TEXT"),
        ("backtrace", "TEXT"),
    ] {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('sqlt_loco_queue') WHERE name = $1)",
        )
        .bind(column)
        .fetch_one(pool)
        .await?;
        if !exists {
            debug!(column, "Adding column to existing sqlt_loco_queue table");
            sqlx::query(AssertSqlSafe(format!(
                "ALTER TABLE sqlt_loco_queue ADD COLUMN {column} {definition}"
            )))
            .execute(pool)
            .await?;
        }
    }

    // Dequeue order for queued jobs, and the (status, updated_at) scans of the
    // reaper and retention sweeps.
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_sqlt_queue_dequeue ON sqlt_loco_queue(priority DESC, \
         run_at, id) WHERE status = 'queued'",
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS idx_sqlt_queue_status_updated_at ON \
         sqlt_loco_queue(status, updated_at)",
    )
    .execute(pool)
    .await?;

    // At most one *queued* job per (name, unique_key); see `enqueue_unique`.
    sqlx::query(AssertSqlSafe(format!(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_sqlt_queue_unique_queued ON sqlt_loco_queue(name, \
         unique_key) WHERE {UNIQUE_QUEUED}"
    )))
    .execute(pool)
    .await?;

    Ok(())
}

/// Predicate of the partial unique index behind `enqueue_unique`. The
/// `ON CONFLICT` target must repeat it verbatim.
const UNIQUE_QUEUED: &str = "status = 'queued' AND unique_key IS NOT NULL";

/// True when another job with this row's name and unique key is queued. The
/// unique index allows only one, so this row cannot become queued too.
const QUEUED_TWIN: &str = "unique_key IS NOT NULL AND EXISTS (SELECT 1 FROM sqlt_loco_queue AS twin \
                           WHERE twin.name = sqlt_loco_queue.name AND twin.unique_key = sqlt_loco_queue.unique_key \
                           AND twin.status = 'queued' AND twin.id <> sqlt_loco_queue.id)";

/// Moves job `id` from `from` back to queued. If a twin with the same unique
/// key is already queued, it moves to `on_twin` instead: the twin will do the
/// work, and requeueing would violate the unique index behind
/// `enqueue_unique`. `run_at: None` keeps the current `run_at`. Returns
/// whether the job was queued.
async fn requeue_unless_twin(
    pool: &SqlitePool,
    id: &str,
    from: JobStatus,
    on_twin: JobStatus,
    run_at: Option<DateTime<Utc>>,
) -> Result<bool> {
    let status: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "UPDATE sqlt_loco_queue SET status = CASE WHEN {QUEUED_TWIN} THEN $1 ELSE $2 END, \
         updated_at = CURRENT_TIMESTAMP, run_at = COALESCE(DATETIME($3), run_at) WHERE id = $4 AND status = $5 \
         RETURNING status"
    )))
    .bind(on_twin.to_string())
    .bind(JobStatus::Queued.to_string())
    .bind(run_at)
    .bind(id)
    .bind(from.to_string())
    .fetch_optional(pool)
    .await?;
    let queued = status.as_deref() == Some(JobStatus::Queued.to_string().as_str());
    if status.is_some() && !queued {
        debug!(job_id = %id, "A twin with the same unique key is queued; not requeueing");
    }
    Ok(queued)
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
    enqueue_unique_on(None, pool, name, data, tags, priority, key).await
}

/// [`enqueue_unique`] onto `queue`.
async fn enqueue_unique_on(
    queue: Option<&str>,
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
    // A worker can take the existing job between the insert and the lookup,
    // leaving nothing queued under the key; the second insert then succeeds.
    for _ in 0..2 {
        let id = Ulid::new().to_string();
        let (column, value) = queue_column(queue, 7);
        let mut insert = sqlx::query_scalar(AssertSqlSafe(format!(
            "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, tags, priority, unique_key{column}) \
             VALUES ($1, $2, $3, CURRENT_TIMESTAMP, $4, $5, $6{value}) ON CONFLICT (name, unique_key) WHERE \
             {UNIQUE_QUEUED} DO NOTHING RETURNING id"
        )))
        .bind(&id)
        .bind(&data)
        .bind(name)
        .bind(&tags_json)
        .bind(priority.unwrap_or(0))
        .bind(key);
        if let Some(queue) = queue {
            insert = insert.bind(queue);
        }
        let inserted: Option<String> = insert.fetch_optional(pool).await?;
        if let Some(id) = inserted {
            debug!(job_id = %id, job_name = %name, key, "Enqueued unique job");
            return Ok(id);
        }
        let existing: Option<String> = sqlx::query_scalar(
            "SELECT id FROM sqlt_loco_queue WHERE name = $1 AND unique_key = $2 AND status = $3",
        )
        .bind(name)
        .bind(key)
        .bind(JobStatus::Queued.to_string())
        .fetch_optional(pool)
        .await?;
        if let Some(id) = existing {
            debug!(job_id = %id, job_name = %name, key, "Unique job already queued");
            return Ok(id);
        }
    }
    Err(crate::Error::string(&format!(
        "could not enqueue unique job `{name}` with key `{key}`"
    )))
}

/// The column and placeholder an insert adds for a job with a queue of its
/// own. A job without one leaves the column out, so it can be enqueued into a
/// table that has not been upgraded yet.
fn queue_column(queue: Option<&str>, placeholder: u8) -> (&'static str, String) {
    match queue {
        Some(_) => (", queue", format!(", ${placeholder}")),
        None => ("", String::new()),
    }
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
    enqueue_on(None, pool, name, data, run_at, interval, tags, priority).await
}

/// [`enqueue`] onto `queue`.
#[allow(clippy::too_many_arguments)]
async fn enqueue_on(
    queue: Option<&str>,
    pool: &SqlitePool,
    name: &str,
    data: JobData,
    run_at: DateTime<Utc>,
    interval: Option<Duration>,
    tags: Option<Vec<String>>,
    priority: Option<i32>,
) -> Result<JobId> {
    let data = serde_json::to_value(data)?;
    let tags_json = match &tags {
        Some(tags) => Some(serde_json::to_value(tags)?),
        None => None,
    };

    #[allow(clippy::cast_possible_truncation)]
    let interval_ms: Option<i64> = interval.map(|i| i.as_millis() as i64);

    let id = Ulid::new().to_string();
    debug!(job_id = %id, job_name = %name, run_at = %run_at, tags = ?tags, priority = ?priority, "Enqueueing job");
    let (column, value) = queue_column(queue, 8);
    let mut insert = sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, interval, tags, priority{column}) \
         VALUES ($1, $2, $3, DATETIME($4), $5, $6, $7{value})"
    )))
    .bind(id.clone())
    .bind(data)
    .bind(name)
    .bind(run_at)
    .bind(interval_ms)
    .bind(tags_json)
    .bind(priority.unwrap_or(0));
    if let Some(queue) = queue {
        insert = insert.bind(queue);
    }
    insert.execute(pool).await?;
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
    enqueue_batch_on(None, pool, name, jobs, tags).await
}

/// [`enqueue_batch`] onto `queue`.
async fn enqueue_batch_on(
    queue: Option<&str>,
    pool: &SqlitePool,
    name: &str,
    jobs: Vec<(JobData, Option<i32>)>,
    tags: Option<Vec<String>>,
) -> Result<Vec<JobId>> {
    if jobs.is_empty() {
        return Ok(Vec::new());
    }

    // Store `run_at` in SQLite's canonical `YYYY-MM-DD HH:MM:SS` text format so
    // it compares correctly against `CURRENT_TIMESTAMP` in `dequeue` — the same
    // normalization the single-job `enqueue` gets from its `DATETIME($4)` wrap.
    // Binding a `DateTime<Utc>` directly would store RFC3339 (`...T...+00:00`),
    // which sorts after `CURRENT_TIMESTAMP` and would hide the job until the
    // next day.
    let run_at = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tags_json = match &tags {
        Some(tags) => Some(serde_json::to_value(tags)?),
        None => None,
    };
    let mut ids = Vec::with_capacity(jobs.len());

    debug!(count = jobs.len(), job_name = %name, run_at = %run_at, tags = ?tags, "Batch enqueueing jobs");
    let mut tx = pool.begin().await?;
    for chunk in jobs.chunks(ENQUEUE_BATCH_CHUNK_SIZE) {
        let mut query_builder = sqlx::query_builder::QueryBuilder::<sqlx::Sqlite>::new(format!(
            "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, interval, tags, priority{}) ",
            if queue.is_some() { ", queue" } else { "" }
        ));

        query_builder.push_values(chunk.iter(), |mut b, (data, priority)| {
            let id = Ulid::new().to_string();
            b.push_bind(id.clone())
                .push_bind(data.clone())
                .push_bind(name.to_string())
                .push_bind(run_at.clone())
                .push_bind(None::<i64>)
                .push_bind(tags_json.clone())
                .push_bind(priority.unwrap_or(0));
            if let Some(queue) = queue {
                b.push_bind(queue.to_string());
            }
            ids.push(id);
        });

        query_builder.build().execute(&mut *tx).await?;
    }
    tx.commit().await?;

    Ok(ids)
}

async fn dequeue(client: &SqlitePool, worker_tags: &[String]) -> Result<Option<Job>> {
    // `BEGIN IMMEDIATE` takes SQLite's write lock up front, so the SELECT below
    // and the UPDATE that claims the row cannot interleave with another worker's
    // — two workers can never be handed the same job. A plain `BEGIN` defers the
    // lock until the first write, leaving the SELECT unprotected. Concurrent
    // workers serialize here, waiting out the connection's `busy_timeout`.
    let mut tx = client.begin_with("BEGIN IMMEDIATE").await?;

    let mut query = String::from(
        "SELECT id, name, task_data, status, run_at, interval, tags, priority
        FROM sqlt_loco_queue
        WHERE
            status = 'queued' AND
            run_at <= CURRENT_TIMESTAMP",
    );

    // An untagged worker takes only untagged jobs; a tagged one takes any job
    // carrying at least one of its tags.
    if worker_tags.is_empty() {
        query.push_str(" AND (tags IS NULL)");
    } else {
        let any_tag_matches =
            vec!["json_extract(tags, '$') LIKE ?"; worker_tags.len()].join(" OR ");
        query.push_str(" AND (tags IS NOT NULL) AND (");
        query.push_str(&any_tag_matches);
        query.push(')');
    }

    query.push_str(" ORDER BY priority DESC, run_at, id LIMIT 1");

    let mut db_query = sqlx::query(AssertSqlSafe(query));

    for tag in worker_tags {
        // The tags column is a JSON array; match the quoted element as a substring.
        db_query = db_query.bind(format!("%\"{tag}\"%"));
    }

    let row = db_query
        .map(|row: SqliteRow| to_job(&row).ok())
        .fetch_optional(&mut *tx)
        .await?
        .flatten();

    if let Some(job) = row {
        trace!(job_id = %job.id, job_name = %job.name, job_tags = ?job.tags, "Dequeueing job for processing");
        sqlx::query(
            "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
        )
        .bind(JobStatus::Processing.to_string())
        .bind(&job.id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(Some(job))
    } else {
        trace!("No jobs available for processing");
        tx.rollback().await?;
        Ok(None)
    }
}

async fn complete_job(pool: &SqlitePool, id: &JobId, interval_ms: Option<i64>) -> Result<()> {
    if let Some(interval_ms) = interval_ms {
        let next_run_at = Utc::now() + chrono::Duration::milliseconds(interval_ms);
        trace!(
            job_id = %id,
            status = "queued",
            next_run_at = %next_run_at,
            "Rescheduling recurring job"
        );
        sqlx::query(
            "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, run_at = \
             DATETIME($2) WHERE id = $3",
        )
        .bind(JobStatus::Queued.to_string())
        .bind(next_run_at)
        .bind(id)
        .execute(pool)
        .await?;
    } else {
        trace!(job_id = %id, status = "completed", "Marking job as completed");
        sqlx::query(
            "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
        )
        .bind(JobStatus::Completed.to_string())
        .bind(id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

async fn fail_job(pool: &SqlitePool, id: &JobId, error: &crate::Error) -> Result<()> {
    let (msg, _) = super::error_parts(error);
    debug!(job_id = %id, error = %msg, "Marking job as failed");
    let error_json = serde_json::json!({ "error": msg });
    sqlx::query(
        "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, task_data = \
         CASE WHEN json_type(task_data) IN ('object', 'null') THEN json_patch(task_data, $2) ELSE task_data \
         END WHERE id = $3",
    )
    .bind(JobStatus::Failed.to_string())
    .bind(error_json)
    .bind(id)
    .execute(pool)
    .await?;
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
         AND status = $3",
    )
    .bind(JobStatus::Cancelled.to_string())
    .bind(name)
    .bind(JobStatus::Queued.to_string())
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
    let status_in = status
        .iter()
        .map(|s| format!("'{s}'"))
        .collect::<Vec<String>>()
        .join(",");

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
    let stale = format!("status = $1 AND updated_at <= DATETIME('now', '-{age_minutes} minute')");

    debug!(age_minutes = age_minutes, "Requeueing stalled jobs");
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE sqlt_loco_queue SET status = $2, updated_at = CURRENT_TIMESTAMP WHERE {stale} AND \
         unique_key IS NULL"
    )))
    .bind(JobStatus::Processing.to_string())
    .bind(JobStatus::Queued.to_string())
    .execute(pool)
    .await?;

    // One at a time, so of several stale twins only the first is requeued.
    let unique: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM sqlt_loco_queue WHERE {stale} AND unique_key IS NOT NULL ORDER BY id"
    )))
    .bind(JobStatus::Processing.to_string())
    .fetch_all(pool)
    .await?;
    for id in unique {
        requeue_unless_twin(pool, &id, JobStatus::Processing, JobStatus::Cancelled, None).await?;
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
                .bind(JobStatus::Failed.to_string())
                .bind(id)
                .fetch_optional(pool)
                .await?;
        let Some(id) = id else { return Ok(0) };
        let queued =
            requeue_unless_twin(pool, &id, JobStatus::Failed, JobStatus::Failed, now).await?;
        return Ok(u64::from(queued));
    }

    debug!("Retrying every failed job");
    let mut moved = sqlx::query(
        "UPDATE sqlt_loco_queue SET status = $1, updated_at = CURRENT_TIMESTAMP, run_at = CURRENT_TIMESTAMP \
         WHERE status = $2 AND unique_key IS NULL",
    )
    .bind(JobStatus::Queued.to_string())
    .bind(JobStatus::Failed.to_string())
    .execute(pool)
    .await?
    .rows_affected();
    let unique: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM sqlt_loco_queue WHERE status = $1 AND unique_key IS NOT NULL ORDER BY id",
    )
    .bind(JobStatus::Failed.to_string())
    .fetch_all(pool)
    .await?;
    for id in unique {
        if requeue_unless_twin(pool, &id, JobStatus::Failed, JobStatus::Failed, now).await? {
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
        let status_in = status_list
            .iter()
            .map(|s| format!("'{s}'"))
            .collect::<Vec<String>>()
            .join(",");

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
    .bind(status.to_string())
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
    super::sql::ping(pool, "sqlt_loco_queue").await
}

/// The jobs `query` matches, newest first.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn find_jobs(pool: &SqlitePool, query: &JobQuery) -> Result<Vec<Job>> {
    let mut select = sqlx::query_builder::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT * FROM sqlt_loco_queue WHERE 1 = 1",
    );
    if let Some(queue) = &query.queue {
        select.push(" AND COALESCE(queue, ");
        select.push_bind(crate::bgworker::DEFAULT_QUEUE);
        select.push(") = ");
        select.push_bind(queue.clone());
    }
    if let Some(status) = &query.status {
        if status.is_empty() {
            return Ok(Vec::new());
        }
        select.push(" AND status IN (");
        let mut values = select.separated(", ");
        for status in status {
            values.push_bind(status.to_string());
        }
        select.push(")");
    }
    select.push(" ORDER BY created_at DESC, id DESC");
    if let Some(limit) = query.limit {
        select.push(" LIMIT ");
        select.push_bind(i64::from(limit));
    }
    let rows = select.build().fetch_all(pool).await?;
    Ok(rows.iter().filter_map(|row| to_job(row).ok()).collect())
}

/// The job with `id`, if there is one.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn find_job(pool: &SqlitePool, id: &str) -> Result<Option<Job>> {
    let row = sqlx::query("SELECT * FROM sqlt_loco_queue WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    row.map(|row| to_job(&row)).transpose()
}

/// Builds the [`SqliteQueue`] provider (pool, registry, run options, token)
/// from config. Factored out of [`create_provider`] so tests can inspect the
/// resulting `run_opts` without needing to downcast the opaque [`Queue`].
async fn build_provider(qcfg: &SqliteQueueConfig) -> Result<SqliteQueue> {
    debug!(
        num_workers = qcfg.num_workers,
        poll_interval = qcfg.poll_interval_sec,
        "Creating job queue provider"
    );
    let pool = connect(qcfg).await.map_err(Box::from)?;
    let registry = JobRegistry::new();
    let token = CancellationToken::new();
    Ok(SqliteQueue {
        pool,
        registry: Arc::new(tokio::sync::Mutex::new(registry)),
        run_opts: RunOpts {
            num_workers: qcfg.num_workers,
            poll_interval_sec: qcfg.poll_interval_sec,
            reaper: qcfg.reaper.clone(),
            retention: qcfg.retention.clone(),
        },
        token,
    })
}

/// Create this provider
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn create_provider(qcfg: &SqliteQueueConfig) -> Result<Queue> {
    Ok(Queue::from_provider(Arc::new(build_provider(qcfg).await?)))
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
        let status_in = status
            .iter()
            .map(|s| format!("'{s}'"))
            .collect::<Vec<String>>()
            .join(",");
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
    use sqlx::{query_as, FromRow, Pool, Sqlite};
    use tokio::time::sleep;

    use super::*;
    use crate::{bgworker::BackgroundWorker, tests_cfg};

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
            (r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z", "<REDACTED>"),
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
            let job = dequeue(&pool, &[])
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
        let dequeued = dequeue(&pool, &["email".to_string()])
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

        assert!(dequeue(&pool, &[]).await.is_ok());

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
        assert!(complete_job(&pool, &job.id, None).await.is_ok());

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

        assert!(complete_job(&pool, &before_complete_job.id, Some(10))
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
            &crate::Error::string("some error")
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
            (0..JOBS * 2).map(|_| async { dequeue(&pool, &[]).await.expect("dequeue") }),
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
            pool: pool.clone(),
            registry: Arc::new(tokio::sync::Mutex::new(JobRegistry::new())),
            run_opts: RunOpts {
                num_workers: 1,
                poll_interval_sec: 1,
                reaper: None,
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
            dequeue(&pool, &[]).await.expect("dequeue").is_none(),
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
        let job = dequeue(&pool, &[]).await.expect("dequeue");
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

        let job = dequeue(&pool, &[]).await.expect("dequeue");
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
            reaper: Some(crate::config::ReaperConfig {
                age_minutes: 5,
                interval_seconds: 30,
            }),
            retention: None,
            pragmas: std::collections::BTreeMap::new(),
        };

        let provider = build_provider(&qcfg).await.expect("build provider");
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
            retention: None,
            pragmas: std::collections::BTreeMap::new(),
        };

        let provider = build_provider(&qcfg).await.expect("build provider");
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
            let job = dequeue(&pool, &[])
                .await
                .expect("dequeue failed")
                .expect("expected a job");
            assert_eq!(&job.id, expected_id);
            assert_eq!(job.priority, expected_priority);
            complete_job(&pool, &job.id, None)
                .await
                .expect("Failed to complete job");
        }

        // No more jobs
        let job = dequeue(&pool, &[]).await.expect("dequeue failed");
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

        struct PanicWorker;
        #[async_trait::async_trait]
        impl BackgroundWorker<()> for PanicWorker {
            fn build(_ctx: &crate::app::AppContext) -> Self {
                Self
            }
            async fn perform(&self, _args: ()) -> crate::Result<()> {
                panic!("intentional panic for testing");
            }
        }

        let mut registry = JobRegistry::new();
        let handler =
            crate::bgworker::erase_worker(PanicWorker, crate::bgworker::JobScope::default());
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
        };
        let token = CancellationToken::new();
        let handles = registry.run::<SqliteDriver>(&pool, &opts, &token, &[]);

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
        let job = dequeue(&pool, &[]).await.expect("dequeue failed");
        assert!(job.is_some());
        let job = job.unwrap();
        assert_eq!(job.id, no_tag_id);
        assert!(job.tags.is_none());

        // Mark the job as completed to remove it from the queued items
        complete_job(&pool, &job.id, None)
            .await
            .expect("Failed to complete job");

        // 2. Worker with "email" tag should get one of the email-tagged jobs
        let job = dequeue(&pool, &["email".to_string()])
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
        complete_job(&pool, &job.id, None)
            .await
            .expect("Failed to complete job");

        // 3. Worker with "email" tag should get the remaining email job
        let job = dequeue(&pool, &["email".to_string()])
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
        complete_job(&pool, &job.id, None)
            .await
            .expect("Failed to complete job");

        // 4. Worker with "sms" tag should get the sms job
        let job = dequeue(&pool, &["sms".to_string()])
            .await
            .expect("dequeue failed");
        assert!(job.is_some());
        let job = job.unwrap();
        assert_eq!(job.id, sms_id);
        assert!(job.tags.is_some());
        assert_eq!(job.tags.as_ref().unwrap(), &vec!["sms".to_string()]);

        // Mark the job as completed
        complete_job(&pool, &job.id, None)
            .await
            .expect("Failed to complete job");

        // 5. No more jobs should be available
        let job = dequeue(&pool, &["email".to_string()])
            .await
            .expect("dequeue failed");
        assert!(job.is_none());

        // 6. No more jobs should be available for untagged worker
        let job = dequeue(&pool, &[]).await.expect("dequeue failed");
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
        let running = dequeue(&pool, &[]).await.unwrap().expect("job is due");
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
        sqlx::query_scalar("SELECT status FROM sqlt_loco_queue WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// A running unique job (`first`) plus a queued twin with the same key.
    async fn running_job_with_queued_twin(pool: &SqlitePool) -> (String, String) {
        let first = enqueue_unique(pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        let running = dequeue(pool, &[]).await.unwrap().expect("job is due");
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

        SqliteDriver::retry_job(&pool, &first, Utc::now())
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
        dequeue(&pool, &[]).await.unwrap().expect("job is due");

        SqliteDriver::retry_job(&pool, &first, Utc::now())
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
        dequeue(&pool, &[]).await.unwrap().expect("twin is due");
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
        fail_job(&pool, &first, &crate::Error::string("boom"))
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

    #[async_trait::async_trait]
    impl BackgroundWorker<()> for Flaky {
        fn build(_ctx: &crate::app::AppContext) -> Self {
            unreachable!()
        }
        async fn perform(&self, (): ()) -> crate::Result<()> {
            let run = self.runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if run < self.fail_first {
                Err(crate::Error::string("flaky failure"))
            } else {
                Ok(())
            }
        }
    }

    fn registry_with(worker: Flaky, policy: Option<RetryPolicy>) -> JobRegistry {
        let mut registry = JobRegistry::new();
        registry
            .insert_handler(
                "Flaky".to_string(),
                crate::bgworker::erase_worker(worker, crate::bgworker::JobScope::default()),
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
        };
        let token = CancellationToken::new();
        let handles = registry.run::<SqliteDriver>(pool, &opts, &token, &[]);
        sleep(wait).await;
        for handle in handles {
            handle.abort();
        }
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
        let registry = registry_with(flaky, Some(retrying(2, Duration::ZERO)));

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
        let registry = registry_with(flaky, Some(retrying(3, Duration::ZERO)));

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
        let registry = registry_with(flaky, Some(retrying(5, Duration::from_secs(3600))));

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
        let registry = registry_with(flaky, None);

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
        dequeue(&pool, &[]).await.unwrap().expect("job is due");
        // Pretend the job was picked up an hour ago.
        age_an_hour(&pool).await;

        let result = crate::bgworker::sql::run_with_heartbeat::<SqliteDriver>(
            &pool,
            &id,
            Duration::from_millis(100),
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
        dequeue(&pool, &[]).await.unwrap().expect("job is due");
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
            "idx_sqlt_queue_dequeue",
            "idx_sqlt_queue_status_updated_at",
            "idx_sqlt_queue_unique_queued",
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
