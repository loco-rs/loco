/// Postgres based background job queue provider
mod notify;
mod relay;

use std::time::Duration;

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
    config::{PostgresQueueConfig, RetentionConfig, WorkerProcessConfig},
    Result,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
pub use sqlx::PgPool;
use sqlx::{
    pool::PoolConnection,
    postgres::{PgConnectOptions, PgPoolOptions},
    AssertSqlSafe, ConnectOptions, Connection, PgConnection, Postgres, Row,
};
use std::fmt::Write;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::Poll,
};
use tokio::runtime::{Handle, RuntimeFlavor};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, trace};

/// `Driver` implementation delegating to the Postgres-specific
/// `dequeue`/`complete_job`/`fail_job` free functions below.
pub struct PgDriver;

impl Driver for PgDriver {
    type Pool = PgPool;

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
        // Without a process, or for a job that runs again, both could be the same job.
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
        let attempts: Option<i32> = sqlx::query_scalar(
            "UPDATE pg_loco_queue SET attempts = attempts + 1, last_error = $2, backtrace = $3 \
             WHERE id = $1 AND ($4::text IS NULL OR (process_id = $4 AND status IN ('processing', 'running'))) \
             RETURNING attempts",
        )
        .bind(id)
        .bind(message)
        .bind(backtrace)
        .bind(claim)
        .fetch_optional(&mut *checkout(pool).await?)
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
        sqlx::query("UPDATE pg_loco_queue SET updated_at = NOW() WHERE id = $1 AND status = $2")
            .bind(id)
            .bind(stored(&JobStatus::Processing))
            .execute(&mut *checkout(pool).await?)
            .await?;
        Ok(())
    }
}

/// The Postgres [`QueueProvider`].
pub struct PgQueue {
    pub pool: PgPool,
    pub registry: Arc<tokio::sync::Mutex<JobRegistry>>,
    pub run_opts: RunOpts,
    pub token: CancellationToken,
    /// Rouses the workers of `registry`.
    wake: process::Wake,
    /// Tells other processes about new jobs, unless turned off.
    notices: Option<notify::Notices>,
    /// The enqueues that wait for a connection.
    relay: relay::Relay,
    /// The queue's table, known once the tables exist.
    table: tokio::sync::OnceCell<QueueTable>,
    /// The app's pools whose database the queue is in, or is not.
    #[cfg(loco_db)]
    apps: SameDatabase,
}

/// Where the queue's table is.
struct QueueTable {
    /// The server and the database, to compare with those of a transaction.
    #[cfg(loco_db)]
    database: String,
    #[cfg(loco_db)]
    oid: String,
    /// The table's name with its schema, quoted.
    #[cfg(loco_db)]
    name: String,
}

/// Names the server and database a connection is on.
#[cfg(loco_db)]
const DATABASE: &str = "(SELECT EXTRACT(EPOCH FROM pg_postmaster_start_time())::text || ' ' || \
                        oid::text FROM pg_database WHERE datname = current_database())";

impl PgQueue {
    /// The queue's table. The first call creates the tables when no worker or
    /// migration has.
    async fn table(&self) -> Result<&QueueTable> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }
        // Each caller waits for a connection before it waits for the others, or they would run
        // into the time limit one after another.
        let mut conn = checkout(&self.pool).await?;
        self.table
            .get_or_try_init(|| async {
                set_up(&mut conn).await?;
                #[cfg(loco_db)]
                let (database, oid, name) =
                    sqlx::query_as::<_, (String, String, String)>(AssertSqlSafe(format!(
                        "SELECT {DATABASE}, c.oid::text, format('%I.%I', n.nspname, c.relname) \
                         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                         WHERE c.relname = 'pg_loco_queue' AND pg_table_is_visible(c.oid)"
                    )))
                    .fetch_one(&mut *conn)
                    .await?;
                Ok(QueueTable {
                    #[cfg(loco_db)]
                    database,
                    #[cfg(loco_db)]
                    oid,
                    #[cfg(loco_db)]
                    name,
                })
            })
            .await
    }

    /// Whether `tx` can write to the queue's table: it is on the same database,
    /// as a role that may.
    #[cfg(loco_db)]
    async fn is_reached_by(&self, tx: &loco_orm::Current) -> Result<bool> {
        if loco_orm::Executor::dialect(tx) != loco_orm::Dialect::Postgres {
            return Ok(false);
        }
        if let Some(known) = self.apps.known(tx) {
            return Ok(known);
        }
        let table = self.table().await?;
        let reached = loco_orm::raw::query::<(bool,)>(&format!(
            "SELECT CASE WHEN {DATABASE} = CAST($1 AS text) THEN \
             has_schema_privilege(c.relnamespace, 'USAGE') AND has_table_privilege(c.oid, 'INSERT') \
             AND has_table_privilege(c.oid, 'SELECT') ELSE FALSE END \
             FROM pg_class c WHERE c.oid = CAST(CAST($2 AS text) AS oid)"
        ))
        .bind(table.database.clone())
        .bind(table.oid.clone())
        .first().on(tx)
        .await?
        .is_some_and(|(reached,)| reached);
        self.apps.remember(tx, reached);
        Ok(reached)
    }
}

#[async_trait]
impl QueueProvider for PgQueue {
    async fn enqueue(
        &self,
        class: String,
        _queue: Option<String>,
        args: serde_json::Value,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
    ) -> Result<Option<String>> {
        self.table().await?;
        Ok(Some(
            add(
                &self.pool,
                &self.relay,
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
        self.table().await?;
        enqueue_batch(&self.pool, &class, jobs, chrono::Utc::now(), tags).await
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
        self.table().await?;
        Ok(Some(
            add(
                &self.pool,
                &self.relay,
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
        self.table().await?;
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
        let table = &self.table().await?.name;
        let ids = transactional::insert(tx, table, UNIQUE_QUEUED, to_text, jobs).await?;
        Ok(Some(ids))
    }

    fn jobs_added(&self, count: usize, tags: Option<&[String]>) {
        self.wake.jobs(count);
        if let Some(notices) = &self.notices {
            notices.added(count, tags);
        }
    }

    fn prepare(&self, job: &mut NewJob) -> Result<()> {
        job.id = Some(job.id_or_new());
        Ok(())
    }

    async fn enqueue_deferred(&self, jobs: Vec<NewJob>) -> Result<()> {
        self.table().await?;
        let mut conn = checkout(&self.pool).await?;
        let mut tx = conn.begin().await?;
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
        // The listener stops with the workers, also when this future is dropped.
        let stop = self.token.child_token();
        let _stop = stop.clone().drop_guard();
        let listener = self.notices.clone().map(|notices| {
            let workers = self.run_opts.num_workers as usize;
            logins().spawn(notices.listen(tags.clone(), workers, self.wake.clone(), stop.clone()))
        });
        // The heartbeat has a connection of its own: the jobs may be using all of the pool.
        let options = self.pool.connect_options();
        let beats = move || {
            let pool = PgPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(HEARTBEAT_TIMEOUT)
                .connect_lazy_with((*options).clone());
            Ok(PgProcesses(pool))
        };
        let registry = self.registry.clone().lock_owned().await;
        let start = move |token: &CancellationToken, process| {
            registry.run::<PgDriver>(&self.pool, &self.run_opts, token, &tags, Some(&process))
        };
        let ran = process::supervise(
            PgProcesses(self.pool.clone()),
            beats,
            &self.run_opts.process,
            self.run_opts.shutdown_timeout,
            &self.token,
            start,
        )
        .await;
        stop.cancel();
        if let Some(listener) = listener {
            let _ = listener.await;
        }
        ran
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
        get_jobs(&self.pool, status, age_days).await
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
        "postgres queue".to_string()
    }

    fn shutdown(&self) -> Result<()> {
        self.token.cancel();
        Ok(())
    }
}

/// The runtime the queue's connections are opened on, a thread of its own. The password exchange
/// (SCRAM) hands the runtime back hundreds of times. On the app's workers each of those waits behind
/// every ready task, so under load a login took longer than a caller may wait.
fn logins() -> &'static tokio::runtime::Runtime {
    static LOGINS: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("loco-queue-pg")
            .enable_all()
            .build()
            .expect("the runtime of the queue's connections starts")
    });
    &LOGINS
}

/// `login`, for [`logins`] to run: its connections stay with the runtime this is called on. That one
/// hears of what the server answers, so its workers go on with a statement themselves. On the thread
/// of [`logins`], every answer would first wake that thread, for it to wake a worker. Not so for a
/// runtime of a single thread: it hears nothing unless somebody waits in it, and the connection can
/// be in use elsewhere by then.
fn answering_here<F: Future>(login: F) -> impl Future<Output = F::Output> + use<F> {
    let here =
        Some(Handle::current()).filter(|here| here.runtime_flavor() == RuntimeFlavor::MultiThread);
    let mut login = Box::pin(login);
    std::future::poll_fn(move |cx| {
        let _here = here.as_ref().map(Handle::enter);
        login.as_mut().poll(cx)
    })
}

/// Takes a connection from the pool: an idle one that answers, or one opened on [`logins`]. Everything
/// here takes its connections this way.
///
/// # Errors
/// [`sqlx::Error::PoolTimedOut`] once the pool's `acquire_timeout` is over, whatever the wait was for.
async fn checkout(pool: &PgPool) -> sqlx::Result<PoolConnection<Postgres>> {
    checkout_within(pool, pool.options().get_acquire_timeout()).await
}

/// [`checkout`], with `limit` in place of the pool's `acquire_timeout`.
async fn checkout_within(pool: &PgPool, limit: Duration) -> sqlx::Result<PoolConnection<Postgres>> {
    let ready = async {
        if let Some(conn) = idle(pool).await {
            return Ok(conn);
        }
        // A set, because dropping one ends its task: no caller, no login.
        wait_or_open(pool, &Login::default()).await
    };
    tokio::time::timeout(limit, ready)
        .await
        .unwrap_or(Err(sqlx::Error::PoolTimedOut))
}

/// A connection nobody uses that still answers.
async fn idle(pool: &PgPool) -> Option<PoolConnection<Postgres>> {
    while let Some(mut conn) = pool.try_acquire() {
        if conn.ping().await.is_ok() {
            return Some(conn);
        }
        // Its server is gone; the next one may be newer.
        drop(conn.detach().close_hard().await);
    }
    None
}

/// [`checkout`] for a health check: a server that refuses the connection is an error at once.
/// The pool would try it again until `acquire_timeout`.
async fn checkout_or_refused(pool: &PgPool) -> sqlx::Result<PoolConnection<Postgres>> {
    let limit = pool.options().get_acquire_timeout();
    let ready = async {
        if let Some(conn) = idle(pool).await {
            return Ok(conn);
        }
        if pool.size() < pool.options().get_max_connections() {
            match PgConnection::connect_with(&pool.connect_options()).await {
                Ok(conn) => drop(conn.close().await),
                Err(sqlx::Error::Io(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                    return Err(sqlx::Error::Io(e));
                }
                // The pool knows which of these to try again.
                Err(_) => {}
            }
        }
        checkout(pool).await
    };
    tokio::time::timeout(limit, ready)
        .await
        .unwrap_or(Err(sqlx::Error::PoolTimedOut))
}

/// The task that opens a connection for a caller.
type Login = Mutex<JoinSet<sqlx::Result<PoolConnection<Postgres>>>>;

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits for a connection somebody gives back, or has one opened on [`logins`], by a task in `login`.
async fn wait_or_open(pool: &PgPool, login: &Login) -> sqlx::Result<PoolConnection<Postgres>> {
    let mut acquiring = Box::pin({
        let pool = pool.clone();
        async move { pool.acquire().await }
    });
    if pool.size() >= pool.options().get_max_connections() {
        // All are in use. The pool wakes this caller with a connection in hand. Only when that one was
        // lost instead, it still has to open another, and is not done at once.
        let mut woken = false;
        let given = std::future::poll_fn(|cx| match acquiring.as_mut().poll(cx) {
            Poll::Ready(given) => Poll::Ready(Some(given)),
            Poll::Pending if std::mem::replace(&mut woken, true) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        })
        .await;
        if let Some(given) = given {
            return given;
        }
    }
    lock(login).spawn_on(answering_here(acquiring), logins().handle());
    match std::future::poll_fn(|cx| lock(login).poll_join_next(cx)).await {
        Some(Ok(opened)) => opened,
        _ => Err(sqlx::Error::PoolClosed),
    }
}

/// Whether the statement may have failed only because its connection was lost.
fn is_lost(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::Protocol(_)
        | sqlx::Error::WorkerCrashed => true,
        // The server ended the session: admin shutdown, crash shutdown, starting up, idle for too long.
        sqlx::Error::Database(err) => err
            .code()
            .is_some_and(|code| matches!(&*code, "57P01" | "57P02" | "57P03" | "57P05")),
        _ => false,
    }
}

async fn connect(cfg: &PostgresQueueConfig) -> Result<PgPool> {
    let failed = |err: sqlx::Error| QueueUnreachable::wrap(&cfg.uri, err);
    loco_orm::__pooler::refuse_misplaced_login(&cfg.uri)
        .map_err(|err| failed(sqlx::Error::Configuration(Box::new(err))))?;
    let mut conn_opts: PgConnectOptions = cfg.uri.parse().map_err(failed)?;
    if !cfg.enable_logging {
        conn_opts = conn_opts.disable_statement_logging();
    }
    conn_opts = conn_opts.options([(loco_orm::__pooler::DIRECT, "1")]);
    let options = PgPoolOptions::new()
        .min_connections(cfg.min_connections)
        .max_connections(cfg.max_connections)
        // [`checkout`] asks a connection that was idle itself. One that is waited for has just answered:
        // the pool asks each when it gets it back.
        .test_before_acquire(false)
        .idle_timeout(Duration::from_millis(cfg.idle_timeout))
        .acquire_timeout(Duration::from_millis(cfg.connect_timeout));
    // The pool also opens its `min_connections` on the runtime it is made on.
    let pool = logins()
        .spawn(answering_here(options.connect_with(conn_opts)))
        .await
        .unwrap_or(Err(sqlx::Error::PoolClosed))
        .map_err(failed)?;
    let mut conn = pool.acquire().await.map_err(failed)?;
    loco_orm::__pooler::route(&mut conn, cfg.session_pooler).await?;
    drop(conn);
    Ok(pool)
}

/// Initialize job tables
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn initialize_database(pool: &PgPool) -> Result<()> {
    set_up(&mut *checkout(pool).await?).await
}

async fn set_up(conn: &mut PgConnection) -> Result<()> {
    // The statements below lock the table, and would wait for every open
    // transaction that has enqueued a job.
    if is_set_up(conn).await? {
        return Ok(());
    }
    debug!("Initializing job database tables");

    // One transaction under an advisory lock: apps starting together queue up
    // here, and the ones that wait find the work done. Postgres DDL is
    // transactional, so a failure leaves nothing half-applied.
    let mut tx = conn.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SETUP_LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    // Check if the table already exists. A query on `pg_class` sees a table that
    // was created while this one waited for the lock; `to_regclass` may not.
    let table_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM pg_class WHERE relname = 'pg_loco_queue' AND \
         pg_table_is_visible(oid))",
    )
    .fetch_one(&mut *tx)
    .await?;

    if table_exists {
        // Auto-migrate: add the priority column to pre-existing tables.
        sqlx::query(
            "ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS priority INT NOT NULL DEFAULT 0",
        )
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::raw_sql(AssertSqlSafe(format!(
            r"
                CREATE TABLE pg_loco_queue (
                    id VARCHAR NOT NULL PRIMARY KEY,
                    name VARCHAR NOT NULL,
                    task_data JSONB NOT NULL,
                    status VARCHAR NOT NULL DEFAULT '{}',
                    run_at TIMESTAMPTZ NOT NULL,
                    interval BIGINT,
                    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                    tags JSONB,
                    priority INT NOT NULL DEFAULT 0
                );
                ",
            JobStatus::Queued
        )))
        .execute(&mut *tx)
        .await?;
    }

    // Tables created before the primary key existed.
    let has_primary_key: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT FROM pg_constraint
            WHERE conrelid = 'pg_loco_queue'::regclass AND contype = 'p'
        )",
    )
    .fetch_one(&mut *tx)
    .await?;
    if !has_primary_key {
        let duplicate: Option<String> = sqlx::query_scalar(
            "SELECT id FROM pg_loco_queue GROUP BY id HAVING COUNT(*) > 1 LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = duplicate {
            return Err(crate::Error::string(&format!(
                "cannot add a primary key to pg_loco_queue: job id '{id}' appears more than \
                 once. Remove the duplicate rows (keep one per id) and start again"
            )));
        }
        debug!("Adding primary key to existing pg_loco_queue table");
        sqlx::query("ALTER TABLE pg_loco_queue ADD PRIMARY KEY (id)")
            .execute(&mut *tx)
            .await?;
    }

    // Columns and indexes added after the first release, on new and existing
    // tables alike.
    sqlx::raw_sql(AssertSqlSafe(format!(
        r"
            ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS attempts INT NOT NULL DEFAULT 0;
            ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS unique_key VARCHAR;
            ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS last_error TEXT;
            ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS backtrace TEXT;
            ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS process_id VARCHAR;
            ALTER TABLE pg_loco_queue ADD COLUMN IF NOT EXISTS recoveries INT NOT NULL DEFAULT 0;
            CREATE TABLE IF NOT EXISTS pg_loco_queue_processes (
                id VARCHAR NOT NULL PRIMARY KEY,
                pid BIGINT NOT NULL,
                started_at TIMESTAMPTZ NOT NULL,
                last_heartbeat_at TIMESTAMPTZ NOT NULL
            );
            CREATE UNIQUE INDEX IF NOT EXISTS pg_loco_queue_unique_ready
                ON pg_loco_queue (name, unique_key) WHERE {UNIQUE_QUEUED};
            CREATE INDEX IF NOT EXISTS pg_loco_queue_next
                ON pg_loco_queue (priority DESC, run_at, id) WHERE status IN ('queued', 'ready');
            CREATE INDEX IF NOT EXISTS pg_loco_queue_status_updated_at
                ON pg_loco_queue (status, updated_at);
        "
    )))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

/// Whether the tables have everything this version adds. Setup is one
/// transaction, so one of its indexes stands for all of it.
async fn is_set_up(conn: &mut PgConnection) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT to_regclass('pg_loco_queue_next') IS NOT NULL")
            .fetch_one(conn)
            .await?,
    )
}

/// How long a heartbeat waits for its connection.
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);

/// The [`Processes`] of a Postgres queue.
#[derive(Clone)]
struct PgProcesses(PgPool);

impl Processes for PgProcesses {
    async fn register(&self, id: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO pg_loco_queue_processes (id, pid, started_at, last_heartbeat_at) VALUES \
             ($1, $2, NOW(), NOW())",
        )
        .bind(id)
        .bind(i64::from(std::process::id()))
        .execute(&mut *checkout(&self.0).await?)
        .await?;
        Ok(())
    }

    async fn beat(&self, id: &str) -> Result<bool> {
        let updated = sqlx::query(
            "UPDATE pg_loco_queue_processes SET last_heartbeat_at = NOW() WHERE id = $1",
        )
        .bind(id)
        .execute(&mut *checkout(&self.0).await?)
        .await?
        .rows_affected();
        Ok(updated > 0)
    }

    async fn recover(&self, config: &WorkerProcessConfig) -> Result<u64> {
        let mut conn = checkout(&self.0).await?;
        let mut tx = conn.begin().await?;
        // Waits for claims being made under these ids (see `dequeue`), so the
        // query after it sees them all.
        sqlx::query(
            "DELETE FROM pg_loco_queue_processes WHERE last_heartbeat_at <= NOW() - INTERVAL '1 \
             second' * $1",
        )
        .bind(f64::from(
            u32::try_from(config.alive_threshold_seconds).unwrap_or(u32::MAX),
        ))
        .execute(&mut *tx)
        .await?;
        let orphans: Vec<(String, i32)> = sqlx::query_as(
            "SELECT id, recoveries FROM pg_loco_queue WHERE status IN ('processing', 'running') AND process_id IS \
             NOT NULL AND NOT EXISTS (SELECT 1 FROM pg_loco_queue_processes AS p WHERE p.id = \
             process_id) ORDER BY id FOR UPDATE SKIP LOCKED",
        )
        .fetch_all(&mut *tx)
        .await?;
        for (id, recoveries) in &orphans {
            if u32::try_from(*recoveries).unwrap_or(0) >= config.max_recoveries {
                give_up(&mut tx, id, config.max_recoveries).await?;
            } else {
                release(&mut tx, id, 1).await?;
            }
        }
        tx.commit().await?;
        Ok(orphans.len() as u64)
    }

    async fn deregister(&self, id: &str) -> Result<u64> {
        let mut conn = checkout(&self.0).await?;
        let mut tx = conn.begin().await?;
        let held: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM pg_loco_queue WHERE status IN ('processing', 'running') AND process_id = $1 ORDER BY \
             id FOR UPDATE",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        for job in &held {
            release(&mut tx, job, 0).await?;
        }
        sqlx::query("DELETE FROM pg_loco_queue_processes WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(held.len() as u64)
    }
}

/// Puts a job its worker did not finish back in the queue, at its old place.
async fn release(conn: &mut PgConnection, id: &str, recovered: i32) -> Result<()> {
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE pg_loco_queue SET status = CASE WHEN {QUEUED_TWIN} THEN 'cancelled' ELSE 'ready' \
         END, process_id = NULL, recoveries = recoveries + $2, updated_at = NOW() WHERE id = $1 AND \
         status IN ('processing', 'running')"
    )))
    .bind(id)
    .bind(recovered)
    .execute(conn)
    .await?;
    Ok(())
}

/// Fails a job whose workers keep dying.
async fn give_up(conn: &mut PgConnection, id: &str, recoveries: u32) -> Result<()> {
    let message = process::gave_up_message(recoveries);
    let failed: Option<(String, Option<String>)> = sqlx::query_as(
        "UPDATE pg_loco_queue SET status = 'failed', process_id = NULL, last_error = $2, backtrace \
         = NULL, updated_at = NOW(), task_data = CASE WHEN jsonb_typeof(task_data) IN ('object', \
         'null') THEN task_data || $3::jsonb ELSE task_data END WHERE id = $1 AND status \
         IN ('processing', 'running') RETURNING name, task_data->>'request_id'",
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
async fn reap(pool: &PgPool, age_minutes: i64, max_recoveries: u32) -> Result<()> {
    let exhausted: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM pg_loco_queue WHERE status IN ('processing', 'running') AND updated_at <= NOW() - \
         INTERVAL '{age_minutes} MINUTE' AND recoveries >= $1"
    )))
    .bind(i32::try_from(max_recoveries).unwrap_or(i32::MAX))
    .fetch_all(&mut *checkout(pool).await?)
    .await?;
    for id in exhausted {
        give_up(&mut *checkout(pool).await?, &id, max_recoveries).await?;
    }
    requeue(pool, &age_minutes).await
}

/// `at` rounded up to the microsecond Postgres stores, so that a job never starts
/// early.
fn timestamp(at: DateTime<Utc>) -> DateTime<Utc> {
    at + chrono::Duration::nanoseconds(999)
}

/// [`timestamp`] as text, for a statement that casts it.
#[cfg(loco_db)]
fn to_text(at: DateTime<Utc>) -> String {
    timestamp(at).to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
}

/// Adds a job under the id it already has. A unique job is dropped when its
/// twin is queued.
async fn insert_with_id(conn: &mut sqlx::PgConnection, job: &NewJob) -> Result<()> {
    if let Some(key) = &job.unique_key
        && queued_under(&mut *conn, &job.class, key).await?.is_some()
    {
        return Ok(());
    }
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO pg_loco_queue (id, task_data, name, run_at, tags, priority, unique_key, status) \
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

/// Key of the advisory lock that serializes [`initialize_database`] across
/// processes.
const SETUP_LOCK_KEY: i64 = 0x6C6F_636F_7175_6575;

/// Predicate of the partial unique index behind `enqueue_unique`. The
/// `ON CONFLICT` target must repeat it verbatim.
const UNIQUE_QUEUED: &str = "status = 'ready' AND unique_key IS NOT NULL";

/// True when another job with this row's name and unique key is queued. The
/// unique index allows only one, so this row cannot become queued too.
const QUEUED_TWIN: &str = "unique_key IS NOT NULL AND EXISTS (SELECT 1 FROM pg_loco_queue AS twin \
                           WHERE twin.name = pg_loco_queue.name AND twin.unique_key = pg_loco_queue.unique_key \
                           AND twin.status IN ('queued', 'ready') AND twin.id <> pg_loco_queue.id)";

/// Moves job `id` from `from` back to queued. If a twin with the same unique
/// key is already queued, it moves to `on_twin` instead: the twin will do the
/// work, and requeueing would violate the unique index behind
/// `enqueue_unique`. `run_at: None` keeps the current `run_at` and counts as a
/// recovery from a dead worker. Returns whether the job was queued.
async fn requeue_unless_twin(
    pool: &PgPool,
    id: &str,
    from: JobStatus,
    on_twin: JobStatus,
    run_at: Option<DateTime<Utc>>,
    claim: Claim<'_>,
) -> Result<bool> {
    let from = in_list(&[from]);
    let status: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "UPDATE pg_loco_queue SET status = CASE WHEN {QUEUED_TWIN} THEN $1 ELSE $2 END, \
         updated_at = NOW(), run_at = COALESCE($3, run_at), process_id = NULL, recoveries = CASE \
         WHEN $3 IS NULL THEN recoveries + 1 ELSE 0 END WHERE id = $4 AND status IN ({from}) AND \
         ($5::text IS NULL OR process_id = $5) RETURNING status"
    )))
    .bind(stored(&on_twin))
    .bind(stored(&JobStatus::Queued))
    .bind(run_at.map(timestamp))
    .bind(id)
    .bind(claim)
    .fetch_optional(&mut *checkout(pool).await?)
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
    executor: impl sqlx::PgExecutor<'e>,
    name: &str,
    key: &str,
) -> Result<Option<JobId>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM pg_loco_queue WHERE name = $1 AND unique_key = $2 AND status IN ('queued', \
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
    pool: &PgPool,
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
        if let Some(id) = queued_under(&mut *checkout(pool).await?, name, key).await? {
            debug!(job_id = %id, job_name = %name, key, "Unique job already queued");
            return Ok(id);
        }
        let id = super::new_job_id();
        let inserted: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
            "INSERT INTO pg_loco_queue (id, task_data, name, run_at, tags, priority, unique_key, \
             status) VALUES ($1, $2, $3, NOW(), $4, $5, $6, 'ready') ON CONFLICT (name, unique_key) \
             WHERE {UNIQUE_QUEUED} DO NOTHING RETURNING id"
        )))
        .bind(&id)
        .bind(&data)
        .bind(name)
        .bind(&tags_json)
        .bind(priority.unwrap_or(0))
        .bind(key)
        .fetch_optional(&mut *checkout(pool).await?)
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
    pool: &PgPool,
    name: &str,
    data: JobData,
    run_at: DateTime<Utc>,
    interval: Option<Duration>,
    tags: Option<Vec<String>>,
    priority: Option<i32>,
) -> Result<JobId> {
    let relay = relay::Relay::default();
    add(pool, &relay, name, data, run_at, interval, tags, priority).await
}

/// [`enqueue`], with the connections of `pool` going from one call to the next through `relay`.
#[allow(clippy::too_many_arguments)]
async fn add(
    pool: &PgPool,
    relay: &relay::Relay,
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
    debug!(job_id = %id, job_name = %name, run_at = %run_at, tags = ?tags, "Enqueueing job");
    let insert = |statement: &'static str| {
        sqlx::query(statement)
            .bind(&id)
            .bind(&data)
            .bind(name)
            .bind(timestamp(run_at))
            .bind(interval_ms)
            .bind(&tags_json)
            .bind(priority.unwrap_or(0))
    };

    // The statement can be repeated, so a connection need not be asked first whether its server is
    // still there: the answer to the statement says so.
    let limit = pool.options().get_acquire_timeout();
    let started = std::time::Instant::now();
    let mut taken = relay.take(pool, limit).await?;
    match timeout(limit / 2, insert(INSERT).execute(&mut *taken.conn)).await {
        Ok(Ok(_)) => {
            relay.pass(taken);
            return Ok(id);
        }
        Ok(Err(err)) if !is_lost(&err) => return Err(err.into()),
        Ok(Err(_)) | Err(_) => drop(taken.conn.detach().close_hard().await),
    }
    loop {
        let left = limit.saturating_sub(started.elapsed()).max(limit / 2);
        let mut conn = checkout_within(pool, left).await?;
        match insert(INSERT_AGAIN).execute(&mut *conn).await {
            Ok(_) => return Ok(id),
            // One whose runtime has ended can still answer the question of `checkout`, when the
            // server is quicker than the first look for its answer.
            Err(err) if is_lost(&err) && started.elapsed() < limit => {
                drop(conn.detach().close_hard().await);
            }
            Err(err) => return Err(err.into()),
        }
    }
}

/// Adds the job of [`enqueue`].
const INSERT: &str = "INSERT INTO pg_loco_queue (id, task_data, name, run_at, interval, tags, \
                      priority, status) VALUES ($1, $2, $3, $4, $5, $6, $7, 'ready')";

/// [`INSERT`], when nobody knows whether it was done. The id is the call's own, so only that statement
/// can have put it there.
const INSERT_AGAIN: &str =
    "INSERT INTO pg_loco_queue (id, task_data, name, run_at, interval, tags, \
                            priority, status) VALUES ($1, $2, $3, $4, $5, $6, $7, 'ready') ON \
                            CONFLICT DO NOTHING";

/// Maximum number of jobs per INSERT statement. Each row binds 7 parameters,
/// so this stays well under Postgres's 65535 bind-parameter cap and bounds the
/// statement size (mirrors Sidekiq's bulk-push chunking). Larger batches are
/// split across multiple statements that all run inside one transaction, so
/// the whole batch is still enqueued atomically regardless of how many chunks
/// it spans.
const ENQUEUE_BATCH_CHUNK_SIZE: usize = 5_000;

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
    pool: &PgPool,
    name: &str,
    jobs: Vec<(JobData, Option<i32>)>,
    run_at: DateTime<Utc>,
    tags: Option<Vec<String>>,
) -> Result<Vec<JobId>> {
    if jobs.is_empty() {
        return Ok(Vec::new());
    }

    let tags_json = match &tags {
        Some(tags) => Some(serde_json::to_value(tags)?),
        None => None,
    };
    let mut ids = Vec::with_capacity(jobs.len());

    debug!(count = jobs.len(), job_name = %name, run_at = %run_at, tags = ?tags, "Batch enqueueing jobs");
    let mut conn = checkout(pool).await?;
    let mut tx = conn.begin().await?;
    for chunk in jobs.chunks(ENQUEUE_BATCH_CHUNK_SIZE) {
        let mut query_builder = sqlx::query_builder::QueryBuilder::<sqlx::Postgres>::new(
            "INSERT INTO pg_loco_queue (id, task_data, name, run_at, interval, tags, priority, status) ",
        );

        query_builder.push_values(chunk.iter(), |mut b, (data, priority)| {
            let id = super::new_job_id();
            b.push_bind(&id)
                .push_bind(data)
                .push_bind(name)
                .push_bind(timestamp(run_at))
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

/// The common table expressions that lock a process and claim the next job of a worker with
/// `worker_tags`. `$1` is the process, and one bind per tag follows it.
///
/// A process that was taken for dead must not claim jobs: nobody would recover them. Its lock makes
/// `recover` wait for this claim.
fn claim_tables(worker_tags: &[String]) -> String {
    // An untagged worker takes only untagged jobs; a tagged one takes any job carrying at least one
    // of its tags. `?` is jsonb's "array contains this string" operator.
    let may_take = if worker_tags.is_empty() {
        "tags IS NULL".to_string()
    } else {
        (0..worker_tags.len())
            .map(|i| format!("tags ? ${}", i + 2))
            .collect::<Vec<_>>()
            .join(" OR ")
    };
    // `status` is a literal, not a bind: a generic plan cannot prove a bound value matches the partial
    // index behind this query. The tags are inside `IS NOT NULL`, which the planner takes to be true
    // of nearly every row. It otherwise expects the index to give more rows than the one it needs, and
    // on a table without fresh statistics reads and sorts the whole queue for each job.
    format!(
        "process AS (SELECT id FROM pg_loco_queue_processes WHERE id = $1 FOR KEY SHARE), \
         next AS MATERIALIZED (SELECT id FROM pg_loco_queue \
         WHERE status IN ('queued', 'ready') AND run_at <= NOW() \
         AND (CASE WHEN {may_take} THEN 1 END) IS NOT NULL \
         AND ($1::text IS NULL OR EXISTS (SELECT 1 FROM process)) \
         ORDER BY priority DESC, run_at, id LIMIT 1 FOR UPDATE SKIP LOCKED), \
         claimed AS (UPDATE pg_loco_queue job SET status = '{running}', updated_at = NOW(), \
         process_id = $1 FROM next WHERE job.id = next.id \
         RETURNING job.id, name, task_data, 'ready' AS status, run_at, interval, tags, priority, \
         attempts)",
        running = stored(&JobStatus::Processing),
    )
}

/// The statement that claims the next job, with the binds of [`claim_tables`].
fn claim_statement(worker_tags: &[String]) -> String {
    format!("WITH {} SELECT * FROM claimed", claim_tables(worker_tags))
}

/// The statement that completes a job and claims the next one, with the binds of [`claim_tables`] and
/// then the id of the job. Its one row tells how many jobs it completed, next to the claimed job.
///
/// The process is locked before the job, as `recover` does it.
fn complete_and_claim_statement(worker_tags: &[String]) -> String {
    format!(
        "WITH {claim}, \
         done AS (UPDATE pg_loco_queue SET status = '{completed}', updated_at = NOW(), process_id = NULL \
         WHERE id = ${id} AND process_id = $1 AND status IN ('processing', 'running') \
         AND (SELECT count(*) FROM process) >= 0 RETURNING 1) \
         SELECT done.completed, claimed.* FROM (SELECT count(*) AS completed FROM done) done \
         LEFT JOIN claimed ON TRUE",
        claim = claim_tables(worker_tags),
        completed = stored(&JobStatus::Completed),
        id = worker_tags.len() + 2,
    )
}

async fn dequeue(client: &PgPool, worker_tags: &[String], claim: Claim<'_>) -> Result<Option<Job>> {
    let mut query = sqlx::query(AssertSqlSafe(claim_statement(worker_tags))).bind(claim);
    for tag in worker_tags {
        query = query.bind(tag);
    }
    // `fetch_all`, because the claim is committed only once the statement has run to its end.
    let mut connection = checkout(client).await?;
    let Some(row) = query.fetch_all(&mut *connection).await?.pop() else {
        return Ok(None);
    };
    let job = to_job(&row)?;
    trace!(job_id = %job.id, job_name = %job.name, job_tags = ?job.tags, "Dequeueing job for processing");
    Ok(Some(job))
}

async fn complete_and_dequeue(
    pool: &PgPool,
    job: &Job,
    worker_tags: &[String],
    claim: &str,
) -> Result<Option<Job>> {
    trace!(job_id = %job.id, status = "completed", "Marking job as completed");
    let mut query =
        sqlx::query(AssertSqlSafe(complete_and_claim_statement(worker_tags))).bind(claim);
    for tag in worker_tags {
        query = query.bind(tag);
    }
    let mut connection = checkout(pool).await?;
    let Some(row) = query.bind(&job.id).fetch_all(&mut *connection).await?.pop() else {
        return Ok(None);
    };
    if row.get::<i64, _>("completed") == 0 {
        super::sql::taken_over(&job.id);
    }
    if row.get::<Option<&str>, _>("id").is_none() {
        return Ok(None);
    }
    // The job is completed whatever is wrong with the next one.
    match to_job(&row) {
        Ok(next) => {
            trace!(job_id = %next.id, job_name = %next.name, job_tags = ?next.tags, "Dequeueing job for processing");
            Ok(Some(next))
        }
        Err(err) => {
            error!(error = %err, "Failed to fetch job from queue");
            Ok(None)
        }
    }
}

async fn complete_job(
    pool: &PgPool,
    id: &JobId,
    interval_ms: Option<i64>,
    claim: Claim<'_>,
) -> Result<()> {
    let done = if let Some(interval_ms) = interval_ms {
        let next_run_at = Utc::now() + chrono::Duration::milliseconds(interval_ms);
        trace!(
            job_id = %id,
            status = "queued",
            run_at = %next_run_at,
            "Rescheduling recurring job"
        );
        sqlx::query(
            "UPDATE pg_loco_queue SET status = $1, updated_at = NOW(), run_at = $2, process_id = \
             NULL, recoveries = 0 WHERE id = $3 AND ($4::text IS NULL OR (process_id = $4 AND \
             status IN ('processing', 'running')))",
        )
        .bind(stored(&JobStatus::Queued))
        .bind(timestamp(next_run_at))
        .bind(id)
        .bind(claim)
        .execute(&mut *checkout(pool).await?)
        .await?
    } else {
        trace!(job_id = %id, status = "completed", "Marking job as completed");
        sqlx::query(
            "UPDATE pg_loco_queue SET status = $1, updated_at = NOW(), process_id = NULL WHERE id = \
             $2 AND ($3::text IS NULL OR (process_id = $3 AND status IN ('processing', 'running')))",
        )
        .bind(stored(&JobStatus::Completed))
        .bind(id)
        .bind(claim)
        .execute(&mut *checkout(pool).await?)
        .await?
    };
    if done.rows_affected() == 0 && claim.is_some() {
        super::sql::taken_over(id);
    }

    Ok(())
}

async fn fail_job(pool: &PgPool, id: &JobId, error: &crate::Error, claim: Claim<'_>) -> Result<()> {
    let (msg, _) = super::error_parts(error);
    debug!(job_id = %id, error = %msg, "Marking job as failed");
    let error_json = serde_json::json!({ "error": msg });
    let failed = sqlx::query(
        "UPDATE pg_loco_queue SET status = $1, updated_at = NOW(), process_id = NULL, task_data = \
         CASE WHEN jsonb_typeof(task_data) IN ('object', 'null') THEN task_data || $2::jsonb ELSE \
         task_data END WHERE id = $3 AND ($4::text IS NULL OR (process_id = $4 AND status \
         IN ('processing', 'running')))",
    )
    .bind(stored(&JobStatus::Failed))
    .bind(error_json)
    .bind(id)
    .bind(claim)
    .execute(&mut *checkout(pool).await?)
    .await?;
    if failed.rows_affected() == 0 && claim.is_some() {
        super::sql::taken_over(id);
    }
    Ok(())
}

/// Cancels jobs in the `pg_loco_queue` table by their name.
///
/// This function updates the status of all jobs with the given `name` and a status of
/// [`JobStatus::Queued`] to [`JobStatus::Cancelled`]. The update also sets the `updated_at` timestamp to the
/// current time.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn cancel_jobs_by_name(pool: &PgPool, name: &str) -> Result<()> {
    debug!(job_name = %name, "Cancelling queued jobs by name");
    sqlx::query(
        "UPDATE pg_loco_queue SET status = $1, updated_at = NOW() WHERE name = $2 AND status IN ('queued', 'ready')",
    )
    .bind(stored(&JobStatus::Cancelled))
    .bind(name)
    .execute(&mut *checkout(pool).await?)
    .await?;
    Ok(())
}

/// Clear all jobs
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn clear(pool: &PgPool) -> Result<()> {
    sqlx::query("DELETE FROM pg_loco_queue")
        .execute(&mut *checkout(pool).await?)
        .await?;
    Ok(())
}

/// Deletes jobs from the `pg_loco_queue` table based on their status.
///
/// This function removes all jobs with a status that matches any of the statuses provided
/// in the `status` argument. The statuses are checked against the `status` column in the
/// database, and any matching rows are deleted.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn clear_by_status(pool: &PgPool, status: Vec<JobStatus>) -> Result<()> {
    let status_in = in_list(&status);

    debug!(status = ?status, "Clearing jobs by status");
    sqlx::query(AssertSqlSafe(format!(
        "DELETE FROM pg_loco_queue WHERE status IN ({status_in})"
    )))
    .execute(&mut *checkout(pool).await?)
    .await?;
    Ok(())
}

/// Deletes jobs from the `pg_loco_queue` table that are older than a specified number of days.
///
/// This function removes jobs that have a `created_at` timestamp older than the provided
/// number of days. Additionally, if a `status` is provided, only jobs with a status matching
/// one of the provided values will be deleted.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn clear_jobs_older_than(
    pool: &PgPool,
    age_days: i64,
    status: Option<&Vec<JobStatus>>,
) -> Result<()> {
    let mut query_builder = sqlx::query_builder::QueryBuilder::<sqlx::Postgres>::new(
        "DELETE FROM pg_loco_queue WHERE created_at < NOW() - INTERVAL '1 day' * ",
    );

    query_builder.push_bind(age_days);

    if let Some(status_list) = status
        && !status_list.is_empty()
    {
        let status_in = in_list(status_list);

        query_builder.push(format!(" AND status IN ({status_in})"));
    }

    debug!(age_days = age_days, status = ?status, "Clearing older jobs");
    query_builder
        .build()
        .execute(&mut *checkout(pool).await?)
        .await?;

    Ok(())
}

/// Deletes up to `batch` jobs in `status` that finished more than `age_days`
/// days ago, returning how many it deleted.
async fn delete_finished_batch(
    pool: &PgPool,
    status: &JobStatus,
    age_days: i64,
    batch: i64,
) -> Result<u64> {
    let result = sqlx::query(
        "DELETE FROM pg_loco_queue WHERE id IN (
            SELECT id FROM pg_loco_queue
            WHERE status = $1 AND updated_at < NOW() - INTERVAL '1 day' * $2
            LIMIT $3
        )",
    )
    .bind(stored(status))
    .bind(age_days)
    .bind(batch)
    .execute(&mut *checkout(pool).await?)
    .await?;
    Ok(result.rows_affected())
}

/// Runs one retention sweep: deletes finished jobs older than the ages in
/// `config`, a batch at a time. Never touches queued or processing jobs.
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn apply_retention(pool: &PgPool, config: &RetentionConfig) -> Result<u64> {
    let deleted = super::sql::sweep_retention(config, |status, age_days, batch| async move {
        delete_finished_batch(pool, &status, age_days, batch).await
    })
    .await?;
    if deleted > 0 {
        debug!(deleted, "retention: deleted finished jobs");
    }
    Ok(deleted)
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
pub async fn requeue(pool: &PgPool, age_minutes: &i64) -> Result<()> {
    let stale = format!(
        "status IN ('processing', 'running') AND updated_at <= NOW() - INTERVAL '{age_minutes} MINUTE'"
    );

    debug!(age_minutes = age_minutes, "Requeueing stalled jobs");
    sqlx::query(AssertSqlSafe(format!(
        "UPDATE pg_loco_queue SET status = $1, updated_at = NOW(), process_id = NULL, recoveries = \
         recoveries + 1 WHERE {stale} AND unique_key IS NULL"
    )))
    .bind(stored(&JobStatus::Queued))
    .execute(&mut *checkout(pool).await?)
    .await?;

    // One at a time, so of several stale twins only the first is requeued.
    let unique: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT id FROM pg_loco_queue WHERE {stale} AND unique_key IS NOT NULL ORDER BY id"
    )))
    .fetch_all(&mut *checkout(pool).await?)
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
pub async fn retry_failed(pool: &PgPool, id: Option<&str>) -> Result<u64> {
    // A failed job whose unique key already has a queued twin stays failed:
    // the twin does the same work, and the unique index allows one.
    let now = Some(Utc::now());
    if let Some(id) = id {
        debug!(job_id = %id, "Retrying failed job");
        let id: Option<String> =
            sqlx::query_scalar("SELECT id FROM pg_loco_queue WHERE status = $1 AND id::text = $2")
                .bind(stored(&JobStatus::Failed))
                .bind(id)
                .fetch_optional(&mut *checkout(pool).await?)
                .await?;
        let Some(id) = id else { return Ok(0) };
        let queued =
            requeue_unless_twin(pool, &id, JobStatus::Failed, JobStatus::Failed, now, None).await?;
        return Ok(u64::from(queued));
    }

    debug!("Retrying every failed job");
    let mut moved = sqlx::query(
        "UPDATE pg_loco_queue SET status = $1, updated_at = NOW(), run_at = NOW(), recoveries = 0 \
         WHERE status = $2 AND unique_key IS NULL",
    )
    .bind(stored(&JobStatus::Queued))
    .bind(stored(&JobStatus::Failed))
    .execute(&mut *checkout(pool).await?)
    .await?
    .rows_affected();
    let unique: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM pg_loco_queue WHERE status = $1 AND unique_key IS NOT NULL ORDER BY id",
    )
    .bind(stored(&JobStatus::Failed))
    .fetch_all(&mut *checkout(pool).await?)
    .await?;
    for id in unique {
        if requeue_unless_twin(pool, &id, JobStatus::Failed, JobStatus::Failed, now, None).await? {
            moved += 1;
        }
    }
    Ok(moved)
}

/// Ping system
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn ping(pool: &PgPool) -> Result<()> {
    trace!("Pinging job queue database");
    sqlx::query("SELECT id FROM pg_loco_queue LIMIT 1")
        .execute(&mut *checkout_or_refused(pool).await?)
        .await?;
    Ok(())
}

/// Retrieves a list of jobs from the `pg_loco_queue` table in the database.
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
    pool: &PgPool,
    status: Option<&Vec<JobStatus>>,
    age_days: Option<i64>,
) -> Result<Vec<Job>> {
    let mut query = String::from("SELECT * FROM pg_loco_queue where true");

    if let Some(status) = status {
        let status_in = in_list(status);
        let _ = write!(query, " AND status in ({status_in})");
    }

    if let Some(age_days) = age_days {
        let _ = write!(
            query,
            " AND created_at <= NOW() - INTERVAL '1 day' * {age_days}"
        );
    }

    debug!(status = ?status, age_days = ?age_days, "Retrieving jobs");
    let rows = sqlx::query(AssertSqlSafe(query))
        .fetch_all(&mut *checkout(pool).await?)
        .await?;
    let jobs = rows.iter().filter_map(|row| to_job(row).ok()).collect();
    debug!(job_count = rows.len(), "Retrieved jobs from database");
    Ok(jobs)
}

/// Builds the [`PgQueue`] provider (pool, registry, run options, token) from
/// config. Factored out of [`create_provider`] so tests can inspect the
/// resulting `run_opts` without needing to downcast the opaque [`Queue`].
async fn build_provider(qcfg: &PostgresQueueConfig, shutdown_timeout: Duration) -> Result<PgQueue> {
    debug!(
        num_workers = qcfg.num_workers,
        poll_interval = qcfg.poll_interval_sec,
        "Creating job queue provider"
    );
    process::check(&qcfg.process)?;
    let pool = connect(qcfg).await?;
    let registry = JobRegistry::new();
    let token = CancellationToken::new(); // Create the token
    Ok(PgQueue {
        notices: qcfg
            .enable_listen_notify
            .then(|| notify::Notices::new(pool.clone())),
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
        token, // Pass the token
        relay: relay::Relay::default(),
        table: tokio::sync::OnceCell::new(),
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
    qcfg: &PostgresQueueConfig,
    shutdown_timeout: Duration,
) -> Result<Queue> {
    Ok(Queue::from_provider(Arc::new(
        build_provider(qcfg, shutdown_timeout).await?,
    )))
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, NaiveTime, TimeZone};
    use insta::{assert_debug_snapshot, with_settings};
    use serde::Serialize;
    use sqlx::{query_as, FromRow};
    use tokio::time::sleep;

    use super::*;
    use crate::{
        jobs::Json,
        tests_cfg::{self, postgres::setup_postgres_database},
    };

    fn reduction() -> &'static [(&'static str, &'static str)] {
        &[
            ("[A-Z0-9]{26}", "<REDACTED>"),
            (
                r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z",
                "<REDACTED>",
            ),
        ]
    }

    #[tokio::test]
    async fn a_refused_connection_fails_the_check_at_once() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let pool = PgPoolOptions::new()
            .acquire_timeout(Duration::from_secs(30))
            .connect_lazy(&format!("postgres://loco:loco@127.0.0.1:{port}/app"))
            .unwrap();
        let failed = timeout(Duration::from_secs(5), ping(&pool))
            .await
            .expect("answers before the pool gives up");
        assert!(failed.is_err());
    }

    #[derive(Debug, Serialize, FromRow)]
    pub struct TableInfo {
        pub table_schema: Option<String>,
        pub column_name: Option<String>,
        pub column_default: Option<String>,
        pub is_nullable: Option<String>,
        pub data_type: Option<String>,
        pub is_updatable: Option<String>,
    }

    async fn get_all_jobs(pool: &PgPool) -> Vec<Job> {
        sqlx::query("select * from pg_loco_queue")
            .fetch_all(pool)
            .await
            .expect("get jobs")
            .iter()
            .filter_map(|row| to_job(row).ok())
            .collect()
    }

    async fn get_job(pool: &PgPool, id: &str) -> Job {
        sqlx::query(AssertSqlSafe(format!(
            "select * from pg_loco_queue where id = '{id}'"
        )))
        .fetch_all(pool)
        .await
        .expect("get jobs")
        .first()
        .and_then(|row| to_job(row).ok())
        .expect("job not found")
    }

    // New setup function that uses our testcontainer
    async fn setup_pg_test() -> (PgPool, tests_cfg::postgres::TestPostgres) {
        let (pg_url, container) = setup_postgres_database().await;
        let pool = PgPool::connect(&pg_url)
            .await
            .expect("Failed to connect to PostgreSQL");

        // Initialize the database
        initialize_database(&pool)
            .await
            .expect("Failed to initialize database");

        (pool, container)
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_job_queued_with_perform_later_runs_on_postgres() {
        let (pg_url, _container) = setup_postgres_database().await;
        let qcfg = PostgresQueueConfig {
            uri: pg_url,
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 2,
            min_connections: 1,
            connect_timeout: 5000,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: None,
            enable_listen_notify: true,
            session_pooler: false,
        };
        let queue = create_provider(&qcfg, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        crate::jobs::record_tests::runs_jobs_on(std::sync::Arc::new(queue), "on postgres", true)
            .await;
    }

    #[cfg(feature = "sqlite")]
    /// Its statements could be mixed up with those of other clients: see `loco_orm::driver::pooler`.
    #[tokio::test]
    async fn a_pooler_that_tracks_no_statements_needs_a_word() {
        let Ok(url) = std::env::var("ORM_PGBOUNCER_URL") else {
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "skipped: the queue behind a pooler: ORM_PGBOUNCER_URL not set"
            );
            return;
        };
        let uri = url.replace("orm_pooled", "orm_pooled_session");
        let config = |session: bool| -> PostgresQueueConfig {
            let config = serde_json::json!({ "uri": &uri, "session_pooler": session });
            serde_json::from_value(config).unwrap()
        };
        let error = connect(&config(false)).await.unwrap_err().to_string();
        assert!(error.contains("session_pooler: true"), "{error}");
        connect(&config(true)).await.unwrap().close().await;
    }

    #[cfg(feature = "sqlite")] // its model is in a SQLite database
    #[tokio::test]
    async fn a_job_without_a_handler_fails_on_postgres() {
        let (pg_url, _container) = setup_postgres_database().await;
        let qcfg = PostgresQueueConfig {
            uri: pg_url,
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 2,
            min_connections: 1,
            connect_timeout: 5000,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: None,
            enable_listen_notify: true,
            session_pooler: false,
        };
        let before = create_provider(&qcfg, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        let after = create_provider(&qcfg, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        crate::jobs::record_tests::fails_until_registered(
            std::sync::Arc::new(before),
            std::sync::Arc::new(after),
            "on postgres",
        )
        .await;
    }

    /// Keeps every worker of the runtime busy, each task handing it back after a moment, as a server
    /// under load does.
    fn load(tasks: usize) -> tokio::task::JoinSet<()> {
        let mut load = tokio::task::JoinSet::new();
        for _ in 0..tasks {
            load.spawn(async {
                loop {
                    let until = std::time::Instant::now() + Duration::from_micros(200);
                    while std::time::Instant::now() < until {
                        std::hint::spin_loop();
                    }
                    tokio::task::yield_now().await;
                }
            });
        }
        load
    }

    /// Jobs queued by 20 callers at once, all of which must succeed; the longest wait.
    async fn slowest_enqueue(queue: &Arc<PgQueue>) -> Duration {
        let mut callers = tokio::task::JoinSet::new();
        for n in 0..20 {
            let queue = queue.clone();
            callers.spawn(async move {
                let started = std::time::Instant::now();
                queue
                    .enqueue(
                        "Job".into(),
                        None,
                        serde_json::json!({ "n": n }),
                        None,
                        None,
                    )
                    .await
                    .unwrap();
                queue.ping().await.unwrap();
                started.elapsed()
            });
        }
        callers.join_all().await.into_iter().max().unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_busy_runtime_does_not_hold_up_the_queue_when_it_starts_or_its_server_returns() {
        let (pg_url, _container) = setup_postgres_database().await;
        let config = serde_json::json!({
            "uri": pg_url, "min_connections": 1, "max_connections": 10, "connect_timeout": 5000,
        });
        let config: PostgresQueueConfig = serde_json::from_value(config).unwrap();
        let queue = build_provider(&config, Duration::from_secs(5))
            .await
            .unwrap();
        let queue = Arc::new(queue);
        let _load = load(200);

        let started = slowest_enqueue(&queue).await;
        // What a restart leaves behind: connections whose server is gone.
        let mut admin = logins()
            .spawn({
                let options = queue.pool.connect_options();
                async move { PgConnection::connect_with(&options).await }
            })
            .await
            .unwrap()
            .unwrap();
        sqlx::query(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = \
             current_database() AND pid <> pg_backend_pid()",
        )
        .execute(&mut admin)
        .await
        .unwrap();
        let returned = slowest_enqueue(&queue).await;
        println!("at the start: {started:?}, after a restart: {returned:?}");
        assert!(
            started < Duration::from_secs(5),
            "at the start: {started:?}"
        );
        assert!(
            returned < Duration::from_secs(5),
            "after a restart: {returned:?}"
        );
    }

    /// A server in front of the database that counts the round trips asked of it, and loses the
    /// connection once a job has been sent when told to.
    #[derive(Default)]
    struct Between {
        round_trips: std::sync::atomic::AtomicUsize,
        lose_next: std::sync::atomic::AtomicBool,
    }

    impl Between {
        async fn listen(self: Arc<Self>, database: std::net::SocketAddr) -> u16 {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                while let Ok((client, _)) = listener.accept().await {
                    let server = tokio::net::TcpStream::connect(database).await.unwrap();
                    let (from_client, mut to_client) = client.into_split();
                    let (mut from_server, to_server) = server.into_split();
                    let back = tokio::spawn(async move {
                        let _ = tokio::io::copy(&mut from_server, &mut to_client).await;
                    });
                    let between = self.clone();
                    tokio::spawn(async move {
                        let _ = between.forward(from_client, to_server, &back).await;
                        back.abort();
                    });
                }
            });
            port
        }

        async fn forward(
            &self,
            mut from: tokio::net::tcp::OwnedReadHalf,
            mut to: tokio::net::tcp::OwnedWriteHalf,
            back: &tokio::task::JoinHandle<()>,
        ) -> std::io::Result<()> {
            use std::sync::atomic::Ordering::SeqCst;
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            // The first message has no type.
            let mut kind = Vec::new();
            loop {
                let len = from.read_i32().await?;
                let mut body = vec![0; usize::try_from(len).unwrap() - 4];
                from.read_exact(&mut body).await?;
                let sync = kind == *b"S";
                let lose = sync && self.lose_next.swap(false, SeqCst);
                if lose {
                    back.abort();
                }
                let mut message = std::mem::take(&mut kind);
                message.extend(len.to_be_bytes());
                message.extend(body);
                // Counted first: the answer can be back before this task runs again.
                if sync {
                    self.round_trips.fetch_add(1, SeqCst);
                }
                to.write_all(&message).await?;
                if lose {
                    // The database has done what it was sent; nobody hears of it.
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    return Ok(());
                }
                kind = vec![from.read_u8().await?];
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_job_is_queued_once_in_one_round_trip_even_when_its_connection_is_lost() {
        use std::sync::atomic::Ordering::SeqCst;
        let (direct, _container) = setup_pg_test().await;
        let options = direct.connect_options();
        let host = (options.get_host(), options.get_port());
        let database = tokio::net::lookup_host(host).await.unwrap().next().unwrap();
        let between = Arc::new(Between::default());
        let port = between.clone().listen(database).await;
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect_with(
                (*options)
                    .clone()
                    .host("127.0.0.1")
                    .port(port)
                    .ssl_mode(sqlx::postgres::PgSslMode::Disable),
            )
            .await
            .unwrap();
        let add = || enqueue(&pool, "Job", JobData::Null, Utc::now(), None, None, None);
        let idle = async || {
            while pool.num_idle() == 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };

        // The first one also prepares the statement.
        add().await.unwrap();
        idle().await;
        let before = between.round_trips.load(SeqCst);
        for _ in 0..10 {
            add().await.unwrap();
            idle().await;
        }
        // The statement, and the check the pool makes when it gets the connection back.
        assert_eq!(between.round_trips.load(SeqCst) - before, 20);

        between.lose_next.store(true, SeqCst);
        let id = add().await.unwrap();
        assert!(!between.lose_next.load(SeqCst));
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM pg_loco_queue")
            .fetch_all(&direct)
            .await
            .unwrap();
        assert_eq!(ids.len(), 12);
        assert!(ids.contains(&id));
    }

    /// Queues `count` jobs at the same time and returns how many are there afterwards.
    async fn add_together(pool: &PgPool, relay: &Arc<relay::Relay>, count: usize) -> i64 {
        let mut calls = tokio::task::JoinSet::new();
        for _ in 0..count {
            let (pool, relay) = (pool.clone(), relay.clone());
            calls.spawn(async move {
                let now = Utc::now();
                add(&pool, &relay, "Job", JobData::Null, now, None, None, None).await
            });
        }
        while let Some(added) = calls.join_next().await {
            added.unwrap().unwrap();
        }
        sqlx::query_scalar("SELECT COUNT(DISTINCT id) FROM pg_loco_queue")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn jobs_queued_together_share_a_connection_without_a_check_between_them() {
        use std::sync::atomic::Ordering::SeqCst;
        let (direct, _container) = setup_pg_test().await;
        let options = direct.connect_options();
        let host = (options.get_host(), options.get_port());
        let database = tokio::net::lookup_host(host).await.unwrap().next().unwrap();
        let between = Arc::new(Between::default());
        let port = between.clone().listen(database).await;
        let options = (*options)
            .clone()
            .host("127.0.0.1")
            .port(port)
            .ssl_mode(sqlx::postgres::PgSslMode::Disable);
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .test_before_acquire(false)
            .connect_with(options)
            .await
            .unwrap();
        let relay = Arc::new(relay::Relay::default());
        // Prepares the statements.
        assert_eq!(add_together(&pool, &relay, 1).await, 1);

        let held = pool.acquire().await.unwrap();
        let calls = tokio::spawn({
            let (pool, relay) = (pool.clone(), relay.clone());
            async move { add_together(&pool, &relay, 160).await }
        });
        while relay.len() < 160 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let before = between.round_trips.load(SeqCst);
        drop(held);
        assert_eq!(calls.await.unwrap(), 161);
        let round_trips = between.round_trips.load(SeqCst) - before;
        // One for each job, a check after every sixteenth, one for the connection held here, and the
        // count with its check.
        assert!((160..=176).contains(&round_trips), "{round_trips}");
        assert_eq!(relay.len(), 0);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn enqueues_do_not_keep_a_connection_from_others() {
        let (pool, _container) = setup_pg_test().await;
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap();
        let relay = Arc::new(relay::Relay::default());
        let mut load = tokio::task::JoinSet::new();
        let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..8 {
            let (pool, relay, done) = (pool.clone(), relay.clone(), done.clone());
            load.spawn(async move {
                loop {
                    let now = Utc::now();
                    add(&pool, &relay, "Job", JobData::Null, now, None, None, None)
                        .await
                        .unwrap();
                    done.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            });
        }
        while done.load(std::sync::atomic::Ordering::SeqCst) < 50 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let before = done.load(std::sync::atomic::Ordering::SeqCst);
        drop(checkout(&pool).await.unwrap());
        let after = done.load(std::sync::atomic::Ordering::SeqCst);
        // Those of the eight that waited already may go first, with sixteen turns each.
        assert!(after - before <= 9 * 16, "{}", after - before);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_enqueue_that_gave_up_leaves_its_connection_to_others() {
        let (pool, _container) = setup_pg_test().await;
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap();
        let relay = relay::Relay::default();
        let limit = Duration::from_millis(50);
        let held = relay.take(&pool, limit).await.unwrap();
        for _ in 0..20 {
            let late = relay.take(&pool, limit).await;
            assert!(matches!(late, Err(sqlx::Error::PoolTimedOut)));
        }
        assert_eq!(relay.len(), 1, "those who gave up are forgotten");
        relay.pass(held);
        let limit = Duration::from_secs(5);
        relay.take(&pool, limit).await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_enqueue_that_is_passed_a_connection_leaves_the_one_it_had_opened_to_others() {
        let (pool, _container) = setup_pg_test().await;
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect_with((*pool.connect_options()).clone())
            .await
            .unwrap();
        let relay = Arc::new(relay::Relay::default());
        let limit = Duration::from_secs(5);
        let held = relay.take(&pool, limit).await.unwrap();
        let waits = tokio::spawn({
            let (pool, relay) = (pool.clone(), relay.clone());
            async move { relay.take(&pool, limit).await }
        });
        while pool.size() < 2 {
            tokio::task::yield_now().await;
        }
        relay.pass(held);
        let _passed = waits.await.unwrap().unwrap();
        let opened = async {
            while pool.num_idle() == 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(limit, opened)
            .await
            .expect("the pool has its second connection");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_queue_with_its_connections_open_does_not_need_the_thread_that_opens_them() {
        let (pg_url, _container) = setup_postgres_database().await;
        let config = serde_json::json!({
            "uri": pg_url, "min_connections": 2, "max_connections": 2, "connect_timeout": 5000,
            "enable_listen_notify": false,
        });
        let config: PostgresQueueConfig = serde_json::from_value(config).unwrap();
        let queue = build_provider(&config, Duration::from_secs(5))
            .await
            .unwrap();
        let queue = Arc::new(queue);
        let add = async |count: usize| {
            let mut calls = tokio::task::JoinSet::new();
            for _ in 0..count {
                let queue = queue.clone();
                calls.spawn(async move {
                    queue
                        .enqueue("Job".to_string(), None, JobData::Null, None, None)
                        .await
                        .unwrap();
                });
            }
            calls.join_all().await;
        };
        add(10).await;

        let (blocked, is_blocked) = tokio::sync::oneshot::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let thread = logins().spawn(async move {
            let _ = blocked.send(());
            released.recv_timeout(Duration::from_secs(3)).is_ok()
        });
        is_blocked.await.unwrap();
        add(50).await;
        let _ = release.send(());
        assert!(
            thread.await.unwrap(),
            "the jobs waited for the thread that opens connections"
        );
    }

    /// It cannot give back what it was given. With a single connection the others wait for it, as they
    /// do with the pool alone.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_caller_that_is_not_polled_has_one_connection_at_most() {
        let (pg_url, _container) = setup_postgres_database().await;
        let limit = Duration::from_secs(2);
        let options = PgPoolOptions::new().test_before_acquire(false);

        let pool = options.clone().max_connections(1);
        let pool = pool.connect(&pg_url).await.unwrap();
        let relay = relay::Relay::default();
        for relayed in [false, true] {
            let mut stopped = Box::pin(async {
                if relayed {
                    relay.take(&pool, limit).await.map(|passed| passed.conn)
                } else {
                    pool.acquire().await
                }
            });
            let held = relay.take(&pool, limit).await.unwrap();
            assert!(futures_util::poll!(&mut stopped).is_pending());
            relay.pass(held);
            let short = Duration::from_millis(300);
            assert!(relay.take(&pool, short).await.is_err(), "{relayed}");
            drop(stopped);
            drop(relay.take(&pool, limit).await.unwrap());
        }

        // From the relay and from the pool: once both are open, once it had the second one opened.
        for open in [2, 1] {
            let pool = options.clone().max_connections(2);
            let pool = pool.connect(&pg_url).await.unwrap();
            let relay = relay::Relay::default();
            let held = relay.take(&pool, limit).await.unwrap();
            let other = if open == 2 {
                Some(pool.acquire().await.unwrap())
            } else {
                None
            };
            let mut stopped = Box::pin(relay.take(&pool, limit));
            assert!(futures_util::poll!(&mut stopped).is_pending());
            // Time for the login.
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(pool.size(), 2);
            relay.pass(held);
            drop(other);
            let next = relay.take(&pool, limit).await;
            assert!(next.is_ok(), "{open} open: it has both");
            stopped.await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_queue_outlives_the_runtimes_it_was_used_on() {
        let (pg_url, _container) = setup_postgres_database().await;
        let config = serde_json::json!({
            "uri": pg_url, "min_connections": 1, "max_connections": 4, "connect_timeout": 5000,
        });
        let config: PostgresQueueConfig = serde_json::from_value(config).unwrap();
        async fn add(queue: &PgQueue) {
            queue
                .enqueue("Job".to_string(), None, JobData::Null, None, None)
                .await
                .unwrap();
        }
        for one_thread in [false, true] {
            // One runtime that ends, and one that is there but that nobody runs.
            for ends in [true, false] {
                let (made, queue) = tokio::sync::oneshot::channel();
                let (end, ended) = std::sync::mpsc::channel::<()>();
                let config = config.clone();
                let owner = std::thread::spawn(move || {
                    let mut builder = if one_thread {
                        tokio::runtime::Builder::new_current_thread()
                    } else {
                        tokio::runtime::Builder::new_multi_thread()
                    };
                    let runtime = builder.worker_threads(1).enable_all().build().unwrap();
                    let queue = runtime.block_on(async {
                        let queue = build_provider(&config, Duration::from_secs(5)).await;
                        let queue = Arc::new(queue.unwrap());
                        add(&queue).await;
                        while queue.pool.num_idle() == 0 {
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                        queue
                    });
                    let runtime = (!ends).then_some(runtime);
                    let _ = made.send(queue);
                    let _ = ended.recv();
                    drop(runtime);
                });
                let queue = queue.await.unwrap();
                let started = std::time::Instant::now();
                for _ in 0..3 {
                    add(&queue).await;
                }
                let took = started.elapsed();
                let _ = end.send(());
                owner.join().unwrap();
                assert!(
                    took < Duration::from_secs(2),
                    "one thread: {one_thread}, ends: {ends}: {took:?}"
                );
            }
        }
        let pool = PgPool::connect(&pg_url).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 16);
    }

    #[tokio::test]
    async fn no_caller_waits_longer_than_the_time_limit_for_a_connection() {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = silent.local_addr().unwrap().port();
        let queue = Arc::new(PgQueue {
            pool: PgPoolOptions::new()
                .max_connections(2)
                .acquire_timeout(Duration::from_millis(500))
                .connect_lazy(&format!("postgres://nobody@127.0.0.1:{port}/none"))
                .unwrap(),
            wake: process::Wake::default(),
            notices: None,
            registry: Arc::new(tokio::sync::Mutex::new(JobRegistry::new())),
            run_opts: RunOpts {
                num_workers: 1,
                poll_interval_sec: 1,
                reaper: None,
                retention: None,
                process: WorkerProcessConfig::default(),
                shutdown_timeout: Duration::from_secs(5),
            },
            token: CancellationToken::new(),
            relay: relay::Relay::default(),
            table: tokio::sync::OnceCell::new(),
            #[cfg(loco_db)]
            apps: SameDatabase::default(),
        });
        let mut callers = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let queue = queue.clone();
            callers.spawn(async move {
                let started = std::time::Instant::now();
                let job = queue.enqueue("Job".into(), None, serde_json::json!({}), None, None);
                assert!(job.await.is_err());
                started.elapsed()
            });
        }
        let slowest = callers.join_all().await.into_iter().max().unwrap();
        assert!(slowest < Duration::from_millis(1500), "{slowest:?}");
    }

    #[tokio::test]
    async fn can_initialize_database() {
        let (pool, _container) = setup_pg_test().await;

        let table_info: Vec<TableInfo> = query_as::<_, TableInfo>(
            "SELECT * FROM information_schema.columns WHERE table_name =
    'pg_loco_queue' ORDER BY ordinal_position",
        )
        .fetch_all(&pool)
        .await
        .unwrap();

        assert_debug_snapshot!(table_info);
    }

    #[tokio::test]
    async fn can_enqueue() {
        let (pool, _container) = setup_pg_test().await;

        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 0);

        let run_at = Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2023, 1, 15)
                .unwrap()
                .and_time(NaiveTime::from_hms_opt(12, 30, 0).unwrap()),
        );

        let job_data: JobData = serde_json::json!({"user_id": 1});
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

        let jobs = get_all_jobs(&pool).await;

        assert_eq!(jobs.len(), 1);
        with_settings!({
                filters => reduction().iter().map(|&(pattern, replacement)|
        (pattern, replacement)),     }, {
                assert_debug_snapshot!(jobs);
            });
    }

    #[tokio::test]
    async fn can_enqueue_batch() {
        let (pool, _container) = setup_pg_test().await;
        assert_eq!(get_all_jobs(&pool).await.len(), 0);

        // Mixed per-job priorities: the default (None → 0), a high and a low
        // value. Dequeue order must follow priority, not insertion order.
        let run_at = Utc::now() - chrono::Duration::minutes(1);
        let jobs = vec![
            (serde_json::json!({"user_id": 1}), None),
            (serde_json::json!({"user_id": 2}), Some(10)),
            (serde_json::json!({"user_id": 3}), Some(-5)),
        ];
        let ids = enqueue_batch(&pool, "BatchJob", jobs, run_at, None)
            .await
            .expect("batch enqueue");
        assert_eq!(ids.len(), 3);
        assert_eq!(get_all_jobs(&pool).await.len(), 3);

        // Returned ids are in input order and carry each job's own priority.
        assert_eq!(get_job(&pool, &ids[0]).await.priority, 0);
        assert_eq!(get_job(&pool, &ids[1]).await.priority, 10);
        assert_eq!(get_job(&pool, &ids[2]).await.priority, -5);

        for expected_user in [2, 1, 3] {
            let job = dequeue(&pool, &[], None)
                .await
                .expect("dequeue ok")
                .expect("a batched job must be dequeueable");
            assert_eq!(
                job.data.get("user_id"),
                Some(&serde_json::json!(expected_user)),
                "batched jobs must be dequeued by priority"
            );
            complete_job(&pool, &job.id, None, None)
                .await
                .expect("complete job");
        }
        assert!(dequeue(&pool, &[], None)
            .await
            .expect("dequeue ok")
            .is_none());

        // Tagged batches bind tags_json for every row; a worker carrying the
        // tag must see them and a tagless worker must not.
        let tagged = enqueue_batch(
            &pool,
            "BatchJob",
            vec![(serde_json::json!({"user_id": 4}), None)],
            run_at,
            Some(vec!["email".to_string()]),
        )
        .await
        .expect("tagged batch enqueue");
        assert_eq!(tagged.len(), 1);
        assert!(
            dequeue(&pool, &[], None)
                .await
                .expect("dequeue ok")
                .is_none(),
            "an untagged worker must not see tagged jobs"
        );
        let job = dequeue(&pool, &["email".to_string()], None)
            .await
            .expect("dequeue ok")
            .expect("a tagged batched job must be dequeueable by a matching worker");
        assert_eq!(job.id, tagged[0]);
        assert_eq!(job.tags, Some(vec!["email".to_string()]));
    }

    #[tokio::test]
    async fn can_enqueue_batch_across_chunks() {
        let (pool, _container) = setup_pg_test().await;
        assert_eq!(get_all_jobs(&pool).await.len(), 0);

        // Span more than two chunks so the multi-statement path runs inside one
        // transaction. All rows must commit together (atomic batch) and every
        // generated id must be unique.
        let count = ENQUEUE_BATCH_CHUNK_SIZE * 2 + 1;
        let jobs = (0..count)
            .map(|i| (serde_json::json!({ "user_id": i }), None))
            .collect::<Vec<_>>();

        let ids = enqueue_batch(&pool, "BatchJob", jobs, Utc::now(), None)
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
        let (pool, _container) = setup_pg_test().await;

        let run_at = Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2023, 1, 15)
                .unwrap()
                .and_time(NaiveTime::from_hms_opt(12, 30, 0).unwrap()),
        );

        let job_data: JobData = serde_json::json!({"user_id": 1});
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
                filters => reduction().iter().map(|&(pattern, replacement)|
        (pattern, replacement)),     }, {
                assert_debug_snapshot!(job_after_dequeue);
            });
    }

    #[tokio::test]
    async fn can_complete_job_without_interval() {
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

        let job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA99").await;

        assert_eq!(job.status, JobStatus::Queued);
        let run_at_before = job.run_at;
        assert!(complete_job(&pool, &job.id, None, None).await.is_ok());

        let job = get_job(&pool, "01JDM0X8EVAM823JZBGKYNBA99").await;

        assert_eq!(job.status, JobStatus::Completed);
        // Completing a one-shot job (no interval) must not rewrite `run_at`:
        // it's inert once the job is done, and should match the SQLite
        // backend's behavior.
        assert_eq!(job.run_at, run_at_before);
    }

    #[tokio::test]
    async fn can_complete_job_with_interval() {
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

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
                filters => reduction().iter().map(|&(pattern, replacement)| (pattern,
        replacement)),     }, {
                assert_debug_snapshot!(after_complete_job);
            });
    }

    #[tokio::test]
    async fn can_fail_job() {
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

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
                filters => reduction().iter().map(|&(pattern, replacement)| (pattern,
        replacement)),     }, {
                assert_debug_snapshot!(after_fail_job);
            });
    }

    #[tokio::test]
    async fn can_cancel_job_by_name() {
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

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
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

        let job_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_ne!(job_count, 0);

        assert!(clear(&pool).await.is_ok());
        let job_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(job_count, 0);
    }

    #[tokio::test]
    async fn can_clear_by_status() {
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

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
        let (pool, _container) = setup_pg_test().await;

        sqlx::query(
           r"INSERT INTO pg_loco_queue (id, name, task_data, status, run_at,created_at, updated_at) VALUES
             ('job1', 'Test Job 1', '{}', 'queued', NOW(), NOW() - INTERVAL '15days', NOW()),
             ('job2', 'Test Job 2', '{}', 'queued', NOW(),NOW() - INTERVAL '5 days', NOW()),
             ('job3', 'Test Job 3', '{}','queued', NOW(), NOW(), NOW())"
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
        let (pool, _container) = setup_pg_test().await;

        sqlx::query(
           r"INSERT INTO pg_loco_queue (id, name, task_data, status, run_at,created_at, updated_at) VALUES
             ('job1', 'Test Job 1', '{}', 'completed', NOW(), NOW() - INTERVAL '20days', NOW()),
             ('job2', 'Test Job 2', '{}', 'failed', NOW(),NOW() - INTERVAL '15 days', NOW()),
             ('job3', 'Test Job 3', '{}', 'completed', NOW(),NOW() - INTERVAL '5 days', NOW()),
             ('job4', 'Test Job 3', '{}','cancelled', NOW(), NOW(), NOW())"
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
        let (pool, _container) = setup_pg_test().await;
        tests_cfg::queue::postgres_seed_data(&pool).await;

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
        let (pool, _container) = setup_pg_test().await;

        sqlx::query(
            r"INSERT INTO pg_loco_queue (id, name, task_data, status, run_at,created_at, updated_at) VALUES
             ('job1', 'Test Job 1', '{}', 'completed', NOW(), NOW() - INTERVAL '20days', NOW()),
             ('job2', 'Test Job 2', '{}', 'failed', NOW(),NOW() - INTERVAL '15 days', NOW()),
             ('job3', 'Test Job 3', '{}', 'completed', NOW(),NOW() - INTERVAL '5 days', NOW()),
             ('job4', 'Test Job 3', '{}','cancelled', NOW(), NOW(), NOW())"
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            get_jobs(
                &pool,
                Some(&vec![JobStatus::Failed, JobStatus::Completed]),
                Some(11)
            )
            .await
            .expect("get jobs")
            .len(),
            2
        );
    }

    #[tokio::test]
    async fn can_retry_failed_jobs() {
        let (pool, _container) = setup_pg_test().await;

        sqlx::query(
            r"INSERT INTO pg_loco_queue (id, name, task_data, status, run_at, created_at, updated_at) VALUES
             ('failed1', 'Failed Job 1', '{}', 'failed', NOW() + INTERVAL '1 day', NOW(), NOW()),
             ('failed2', 'Failed Job 2', '{}', 'failed', NOW(), NOW(), NOW()),
             ('stuck', 'Stuck Job', '{}', 'processing', NOW(), NOW(), NOW()),
             ('done', 'Done Job', '{}', 'completed', NOW(), NOW(), NOW())"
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

        // Nothing else moved.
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
        let (pool, _container) = setup_pg_test().await;

        sqlx::query(
            r"INSERT INTO pg_loco_queue (id, name, task_data, status, run_at,created_at, updated_at) VALUES
             ('job1', 'Test Job 1', '{}', 'processing', NOW(),NOW(), NOW() - INTERVAL '20 minutes'),
             ('job2', 'Test Job 2', '{}', 'processing', NOW(),NOW(), NOW() - INTERVAL '5 minutes'),
             ('job3', 'Test Job 3', '{}', 'completed', NOW(),NOW(),NOW() - INTERVAL '5 minutes'),
             ('job4', 'Test Job 4', '{}', 'queued', NOW(),NOW(), NOW()),
             ('job5', 'Test Job 5', '{}', 'processing', NOW(), NOW(), NOW())"
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Processing]), None)
                .await
                .expect("get jobs")
                .len(),
            3
        );
        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Queued]), None)
                .await
                .expect("get jobs")
                .len(),
            1
        );

        requeue(&pool, &10).await.expect("update jobs");

        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Processing]), None)
                .await
                .expect("get jobs")
                .len(),
            2
        );
        assert_eq!(
            get_jobs(&pool, Some(&vec![JobStatus::Queued]), None)
                .await
                .expect("get jobs")
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn create_provider_wires_reaper_config() {
        let (pg_url, _container) = tests_cfg::postgres::setup_postgres_database().await;
        let qcfg = PostgresQueueConfig {
            uri: pg_url,
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 1,
            min_connections: 1,
            connect_timeout: 5000,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            process: crate::config::WorkerProcessConfig::default(),
            reaper: Some(crate::config::ReaperConfig {
                age_minutes: 5,
                interval_seconds: 30,
            }),
            retention: None,
            enable_listen_notify: true,
            session_pooler: false,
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
        let (pg_url, _container) = tests_cfg::postgres::setup_postgres_database().await;
        let qcfg = PostgresQueueConfig {
            uri: pg_url,
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 1,
            min_connections: 1,
            connect_timeout: 5000,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: None,
            enable_listen_notify: true,
            session_pooler: false,
        };

        let provider = build_provider(&qcfg, std::time::Duration::from_secs(5))
            .await
            .expect("build provider");
        assert!(provider.run_opts.reaper.is_none());
    }

    #[tokio::test]
    async fn enqueue_at_future_job_is_not_dequeued_until_due() {
        let (pool, _container) = setup_pg_test().await;

        let provider = PgQueue {
            relay: relay::Relay::default(),
            table: tokio::sync::OnceCell::new(),
            apps: SameDatabase::default(),
            pool: pool.clone(),
            wake: process::Wake::default(),
            notices: None,
            registry: Arc::new(tokio::sync::Mutex::new(JobRegistry::new())),
            run_opts: RunOpts {
                num_workers: 1,
                poll_interval_sec: 1,
                reaper: None,
                retention: None,
                process: WorkerProcessConfig::default(),
                shutdown_timeout: std::time::Duration::from_secs(5),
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

    #[tokio::test]
    async fn can_dequeue_with_priority_extremes_and_ties() {
        let (pool, _container) = setup_pg_test().await;
        let base_time = Utc::now() - chrono::Duration::minutes(10);

        let scenarios = [
            ("PriorityMax", i32::MAX, 4_i64, 1_i32),
            ("PriorityTieEarly", 42_i32, 1_i64, 2_i32),
            ("PriorityTieLate", 42_i32, 3_i64, 3_i32),
            ("PriorityZero", 0_i32, 0_i64, 4_i32),
            ("PriorityMin", i32::MIN, 2_i64, 5_i32),
        ];

        for (name, priority, minute_offset, index) in scenarios {
            enqueue(
                &pool,
                name,
                serde_json::json!({ "index": index }),
                base_time + chrono::Duration::minutes(minute_offset),
                None,
                None,
                Some(priority),
            )
            .await
            .expect("enqueue test job");
        }

        for expected_index in [1, 2, 3, 4, 5] {
            let job = dequeue(&pool, &[], None).await.expect("dequeue failed");
            assert!(job.is_some());
            let job = job.unwrap();
            assert_eq!(
                job.data.get("index"),
                Some(&serde_json::json!(expected_index))
            );
            complete_job(&pool, &job.id, None, None)
                .await
                .expect("complete job");
        }

        let job = dequeue(&pool, &[], None).await.expect("dequeue failed");
        assert!(job.is_none());
    }

    #[tokio::test]
    async fn can_handle_worker_panic() {
        let (pool, _container) = setup_pg_test().await;

        let job_data: JobData = serde_json::json!(null);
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
        let handles = registry.run::<PgDriver>(&pool, &opts, &token, &[], None);

        // Until the worker has run the job.
        for _ in 0..300 {
            if get_job(&pool, &job_id).await.status == JobStatus::Failed {
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }

        // Stop the worker
        for handle in handles {
            handle.abort();
        }

        // Verify the job is marked as failed
        let failed_job = get_job(&pool, &job_id).await;
        assert_eq!(failed_job.status, JobStatus::Failed);

        // Verify the error message stored in job data
        let error_msg = failed_job
            .data
            .as_array()
            .and_then(|arr| arr.get(1))
            .and_then(|obj| obj.as_object())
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
        let (pool, _container) = setup_pg_test().await;

        // Add a job with email tag
        let run_at = Utc::now() - chrono::Duration::minutes(5); // In the past so it's ready to process
        let job_data = serde_json::json!({"user_id": 1});

        // Insert email job
        let email_tags = Some(vec!["email".to_string()]);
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

    async fn attempts(pool: &PgPool, id: &str) -> i32 {
        sqlx::query_scalar("SELECT attempts FROM pg_loco_queue WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn enqueue_now(pool: &PgPool, name: &str) -> JobId {
        enqueue(
            pool,
            name,
            serde_json::json!(null),
            Utc::now(),
            None,
            None,
            None,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn enqueue_unique_returns_the_queued_job_for_a_repeated_key() {
        let (pool, _container) = setup_pg_test().await;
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
    async fn concurrent_enqueue_unique_calls_share_one_job() {
        let (pool, _container) = setup_pg_test().await;

        let calls = (0..20).map(|_| {
            let pool = pool.clone();
            tokio::spawn(async move {
                enqueue_unique(&pool, "Sync", serde_json::json!(null), None, None, "k").await
            })
        });
        let mut ids = Vec::new();
        for call in calls {
            ids.push(call.await.unwrap().unwrap());
        }

        ids.dedup();
        assert_eq!(ids.len(), 1);
        assert_eq!(get_all_jobs(&pool).await.len(), 1);
    }

    #[tokio::test]
    async fn enqueue_unique_adds_a_new_job_once_the_queued_one_is_running() {
        let (pool, _container) = setup_pg_test().await;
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

    async fn status_of(pool: &PgPool, id: &str) -> String {
        let stored: String = sqlx::query_scalar("SELECT status FROM pg_loco_queue WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap();
        super::super::sql::parse_status(&stored)
            .unwrap()
            .to_string()
    }

    #[tokio::test]
    async fn retry_and_reaper_cancel_a_unique_job_whose_twin_is_queued() {
        let (pool, _container) = setup_pg_test().await;
        let first = enqueue_unique(&pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");
        let twin = enqueue_unique(&pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        PgDriver::retry_job(&pool, &first, Utc::now(), None)
            .await
            .expect("retry must not hit the unique index");
        assert_eq!(status_of(&pool, &first).await, "cancelled");

        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("twin is due");
        let third = enqueue_unique(&pool, "Sync", serde_json::json!(null), None, None, "k")
            .await
            .unwrap();
        sqlx::query("UPDATE pg_loco_queue SET updated_at = NOW() - INTERVAL '1 hour'")
            .execute(&pool)
            .await
            .unwrap();
        requeue(&pool, &1)
            .await
            .expect("a twin must not block the reaper");
        assert_eq!(status_of(&pool, &twin).await, "cancelled");
        assert_eq!(status_of(&pool, &third).await, "queued");
    }

    #[tokio::test]
    async fn plain_enqueue_is_never_deduplicated() {
        let (pool, _container) = setup_pg_test().await;
        enqueue_now(&pool, "Sync").await;
        enqueue_now(&pool, "Sync").await;
        assert_eq!(get_all_jobs(&pool).await.len(), 2);
    }

    #[tokio::test]
    async fn initialize_database_upgrades_a_table_from_before_retries() {
        let (pg_url, _container) = setup_postgres_database().await;
        let pool = PgPool::connect(&pg_url).await.unwrap();
        sqlx::query(
            "CREATE TABLE pg_loco_queue (id VARCHAR NOT NULL, name VARCHAR NOT NULL, task_data \
             JSONB NOT NULL, status VARCHAR NOT NULL DEFAULT 'queued', run_at TIMESTAMPTZ NOT \
             NULL, interval BIGINT, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), updated_at \
             TIMESTAMPTZ NOT NULL DEFAULT NOW(), tags JSONB, priority INT NOT NULL DEFAULT 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let old = enqueue_now(&pool, "Old").await;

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

    fn flaky(fail_first: usize) -> (Flaky, Arc<std::sync::atomic::AtomicUsize>) {
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        (
            Flaky {
                fail_first,
                runs: runs.clone(),
            },
            runs,
        )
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

    async fn run_for(registry: &JobRegistry, pool: &PgPool, wait: Duration) {
        let opts = RunOpts {
            num_workers: 1,
            poll_interval_sec: 1,
            reaper: None,
            retention: None,
            process: WorkerProcessConfig::default(),
            shutdown_timeout: std::time::Duration::from_secs(5),
        };
        let token = CancellationToken::new();
        let handles = registry.run::<PgDriver>(pool, &opts, &token, &[], None);
        sleep(wait).await;
        for handle in handles {
            handle.abort();
        }
    }

    #[tokio::test]
    async fn a_failing_job_runs_max_retries_more_times_then_fails() {
        let (pool, _container) = setup_pg_test().await;
        let id = enqueue_now(&pool, "Flaky").await;
        let (worker, runs) = flaky(usize::MAX);
        let registry = registry_with(worker, Some(retrying(2, Duration::ZERO))).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Failed);
        assert_eq!(attempts(&pool, &id).await, 3);
    }

    #[tokio::test]
    async fn a_job_that_succeeds_on_retry_completes() {
        let (pool, _container) = setup_pg_test().await;
        let id = enqueue_now(&pool, "Flaky").await;
        let (worker, runs) = flaky(1);
        let registry = registry_with(worker, Some(retrying(3, Duration::ZERO))).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Completed);
    }

    #[tokio::test]
    async fn a_retry_waits_for_its_backoff() {
        let (pool, _container) = setup_pg_test().await;
        let id = enqueue_now(&pool, "Flaky").await;
        let (worker, runs) = flaky(usize::MAX);
        let registry = registry_with(worker, Some(retrying(5, Duration::from_secs(3600)))).await;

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
        let (pool, _container) = setup_pg_test().await;
        let id = enqueue_now(&pool, "Flaky").await;
        let (worker, runs) = flaky(usize::MAX);
        let registry = registry_with(worker, None).await;

        run_for(&registry, &pool, Duration::from_millis(1500)).await;

        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Failed);
    }

    async fn age_an_hour(pool: &PgPool) {
        sqlx::query("UPDATE pg_loco_queue SET updated_at = NOW() - INTERVAL '60 minutes'")
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_running_job_heartbeats_so_the_reaper_skips_it() {
        let (pool, _container) = setup_pg_test().await;
        let id = enqueue_now(&pool, "Slow").await;
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");
        // Pretend the job was picked up an hour ago.
        age_an_hour(&pool).await;

        let result = crate::bgworker::sql::run_with_heartbeat::<PgDriver>(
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
        let (pool, _container) = setup_pg_test().await;
        let id = enqueue_now(&pool, "Slow").await;
        dequeue(&pool, &[], None)
            .await
            .unwrap()
            .expect("job is due");
        age_an_hour(&pool).await;

        requeue(&pool, &30).await.unwrap();
        assert_eq!(get_job(&pool, &id).await.status, JobStatus::Queued);
    }

    const OLD_TABLE: &str = "CREATE TABLE pg_loco_queue (id VARCHAR NOT NULL, name VARCHAR NOT \
        NULL, task_data JSONB NOT NULL, status VARCHAR NOT NULL DEFAULT 'queued', run_at \
        TIMESTAMPTZ NOT NULL, interval BIGINT, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), \
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), tags JSONB, priority INT NOT NULL \
        DEFAULT 0)";

    async fn index_names(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT indexname::text FROM pg_indexes WHERE tablename = 'pg_loco_queue' ORDER BY 1",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn has_primary_key(pool: &PgPool) -> bool {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM pg_constraint WHERE conrelid = 'pg_loco_queue'::regclass \
             AND contype = 'p')",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn setup_creates_the_primary_key_and_indexes_and_is_idempotent() {
        let (pool, _container) = setup_pg_test().await;
        initialize_database(&pool).await.unwrap();

        assert!(has_primary_key(&pool).await);
        let names = index_names(&pool).await;
        for expected in [
            "pg_loco_queue_next",
            "pg_loco_queue_status_updated_at",
            "pg_loco_queue_unique_ready",
        ] {
            assert!(
                names.iter().any(|n| n == expected),
                "missing {expected}: {names:?}"
            );
        }
    }

    #[tokio::test]
    async fn setup_adds_the_primary_key_to_an_existing_table() {
        let (pg_url, _container) = setup_postgres_database().await;
        let pool = PgPool::connect(&pg_url).await.unwrap();
        sqlx::query(OLD_TABLE).execute(&pool).await.unwrap();
        let id = enqueue_now(&pool, "Old").await;
        assert!(!has_primary_key(&pool).await);

        initialize_database(&pool).await.unwrap();
        initialize_database(&pool).await.unwrap();

        assert!(has_primary_key(&pool).await);
        assert!(index_names(&pool)
            .await
            .contains(&"pg_loco_queue_next".to_string()));
        assert_eq!(get_job(&pool, &id).await.name, "Old");
    }

    #[tokio::test]
    async fn completing_a_job_claims_the_next_one() {
        let (pool, _container) = setup_pg_test().await;
        PgProcesses(pool.clone()).register("me").await.unwrap();
        for name in ["first", "second"] {
            enqueue_now(&pool, name).await;
        }
        let first = dequeue(&pool, &[], Some("me")).await.unwrap().unwrap();
        assert_eq!(first.name, "first");

        let next = PgDriver::complete_and_dequeue(&pool, &first, &[], Some("me")).await;
        let Ok(Completed::AndClaimed(Some(second))) = next else {
            panic!("{next:?}");
        };
        assert_eq!(second.name, "second");
        assert_eq!(get_job(&pool, &first.id).await.status, JobStatus::Completed);
        assert_eq!(
            get_job(&pool, &second.id).await.status,
            JobStatus::Processing
        );

        // A job another worker holds now is left alone.
        sqlx::query("UPDATE pg_loco_queue SET process_id = 'other' WHERE id = $1")
            .bind(&second.id)
            .execute(&pool)
            .await
            .unwrap();
        let next = PgDriver::complete_and_dequeue(&pool, &second, &[], Some("me")).await;
        assert!(matches!(next, Ok(Completed::AndClaimed(None))), "{next:?}");
        assert_eq!(
            get_job(&pool, &second.id).await.status,
            JobStatus::Processing
        );

        // A process that was taken for dead claims nothing.
        enqueue_now(&pool, "third").await;
        sqlx::query("DELETE FROM pg_loco_queue_processes")
            .execute(&pool)
            .await
            .unwrap();
        let next = PgDriver::complete_and_dequeue(&pool, &second, &[], Some("me")).await;
        assert!(matches!(next, Ok(Completed::AndClaimed(None))), "{next:?}");
    }

    #[tokio::test]
    async fn the_next_job_is_found_through_the_index() {
        let (pool, _container) = setup_pg_test().await;
        let mut conn = pool.acquire().await.unwrap();
        // A backlog that arrived since the last ANALYZE, then the same one with statistics.
        for statement in [
            "INSERT INTO pg_loco_queue (id, name, task_data, status, run_at) SELECT 'job' || n, \
             'A', '{}', 'ready', NOW() FROM generate_series(1, 1000) n",
            "ANALYZE pg_loco_queue",
        ] {
            sqlx::query(statement).execute(&mut *conn).await.unwrap();
            let mail = vec!["mail".to_string()];
            for claim in [
                claim_statement(&[]),
                claim_statement(&mail),
                complete_and_claim_statement(&[]).replace("$2", "'job1'"),
                complete_and_claim_statement(&mail).replace("$3", "'job1'"),
            ] {
                let claim = claim
                    .replace("$1", "'worker'::text")
                    .replace("$2", "'mail'");
                let plan: Vec<String> =
                    sqlx::query_scalar(AssertSqlSafe(format!("EXPLAIN {claim}")))
                        .fetch_all(&mut *conn)
                        .await
                        .unwrap();
                let plan = plan.join("\n");
                assert!(plan.contains("using pg_loco_queue_next"), "{plan}");
                assert!(!plan.contains("Sort"), "{plan}");
            }
        }
    }

    #[tokio::test]
    async fn setup_adds_the_indexes_to_a_table_that_has_every_column() {
        let (pool, _container) = setup_pg_test().await;
        for index in ["pg_loco_queue_next", "pg_loco_queue_unique_ready"] {
            sqlx::query(AssertSqlSafe(format!("DROP INDEX {index}")))
                .execute(&pool)
                .await
                .unwrap();
        }

        initialize_database(&pool).await.unwrap();

        let names = index_names(&pool).await;
        for index in ["pg_loco_queue_next", "pg_loco_queue_unique_ready"] {
            assert!(names.iter().any(|name| name == index), "{names:?}");
        }
    }

    #[tokio::test]
    async fn setup_fails_clearly_on_duplicate_ids() {
        let (pg_url, _container) = setup_postgres_database().await;
        let pool = PgPool::connect(&pg_url).await.unwrap();
        sqlx::query(OLD_TABLE).execute(&pool).await.unwrap();
        for _ in 0..2 {
            sqlx::query(
                "INSERT INTO pg_loco_queue (id, name, task_data, run_at) VALUES ('dup', 'A', \
                 '{}', NOW())",
            )
            .execute(&pool)
            .await
            .unwrap();
        }

        let err = initialize_database(&pool).await.unwrap_err().to_string();
        assert!(err.contains("'dup' appears more than once"), "{err}");
        assert!(!has_primary_key(&pool).await);
    }

    #[tokio::test]
    async fn concurrent_setup_calls_all_succeed() {
        let (pg_url, _container) = setup_postgres_database().await;
        let pool = PgPool::connect(&pg_url).await.unwrap();
        let results =
            futures_util::future::join_all((0..8).map(|_| initialize_database(&pool))).await;
        for result in results {
            result.unwrap();
        }
        assert!(has_primary_key(&pool).await);
    }

    async fn insert_job(pool: &PgPool, id: &str, status: JobStatus, age_days: i64) {
        sqlx::query(
            "INSERT INTO pg_loco_queue (id, name, task_data, status, run_at, updated_at) VALUES \
             ($1, 'J', '{}', $2, NOW(), NOW() - INTERVAL '1 day' * $3)",
        )
        .bind(id)
        .bind(status.to_string())
        .bind(age_days)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn remaining_ids(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT id FROM pg_loco_queue ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn retention_deletes_only_old_finished_jobs_with_an_age() {
        let (pool, _container) = setup_pg_test().await;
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
        let (pool, _container) = setup_pg_test().await;
        insert_job(&pool, "completed_old", JobStatus::Completed, 1000).await;
        let deleted = apply_retention(&pool, &RetentionConfig::default())
            .await
            .unwrap();
        assert_eq!(deleted, 0);
        assert_eq!(remaining_ids(&pool).await, ["completed_old"]);
    }

    #[tokio::test]
    async fn retention_loops_over_batches() {
        let (pool, _container) = setup_pg_test().await;
        sqlx::query(
            "INSERT INTO pg_loco_queue (id, name, task_data, status, run_at, updated_at) SELECT \
             'job' || g, 'J', '{}', 'completed', NOW(), NOW() - INTERVAL '30 days' FROM \
             generate_series(1, 2500) g",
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
