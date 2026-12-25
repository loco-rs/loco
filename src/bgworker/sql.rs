/// Shared SQL-backed background job queue primitives.
///
/// This module holds the code that is identical between the Postgres
/// (`pg.rs`) and `SQLite` (`sqlt.rs`) queue providers: the `Job` model, the
/// `JobRegistry` (worker registration + run loop), and `RunOpts`. Each
/// backend supplies its own pool type and the three DB-coupled operations
/// (`dequeue`/`complete_job`/`fail_job`) through the [`Driver`] trait.
use std::{collections::HashMap, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use tokio::{task::JoinHandle, time::sleep};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, trace};

use super::JobStatus;
use super::{
    execution::Execution,
    process::{self, ProcessId},
};
pub use super::{Job, JobData, JobHandler, JobId, RetryPolicy};
use crate::{
    config::{ReaperConfig, RetentionConfig, WorkerProcessConfig},
    error_reporter::ErrorReporter,
    Error, Result,
};

/// A row's `task_data`.
///
/// `SQLite` gives a `JSON` column numeric affinity, so arguments that are a
/// bare number come back as an integer or a real, not as text.
fn task_data<R>(row: &R) -> Result<serde_json::Value>
where
    R: sqlx::Row,
    for<'a> &'a str: sqlx::ColumnIndex<R>,
    for<'r> serde_json::Value: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<i64>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<f64>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
{
    let error = match row.try_get::<serde_json::Value, _>("task_data") {
        Ok(data) => return Ok(data),
        Err(error) => error,
    };
    if let Ok(Some(integer)) = row.try_get::<Option<i64>, _>("task_data") {
        return Ok(integer.into());
    }
    if let Ok(Some(real)) = row.try_get::<Option<f64>, _>("task_data") {
        return Ok(real.into());
    }
    Err(error.into())
}

/// The value the `status` column has for `status`.
///
/// Workers of 1.x take every `queued` row and give back `processing` ones, and
/// cannot read the arguments of a job queued by this version. So its rows have
/// two values that 1.x does not look for. Rows with the 1.x values are read as
/// before: see [`in_list`].
pub(super) fn stored(status: &JobStatus) -> &'static str {
    match status {
        JobStatus::Queued => "ready",
        JobStatus::Processing => "running",
        JobStatus::Completed => "completed",
        JobStatus::Failed => "failed",
        JobStatus::Cancelled => "cancelled",
    }
}

/// Reads the `status` column, whichever version wrote it.
pub(super) fn parse_status(stored: &str) -> std::result::Result<JobStatus, String> {
    match stored {
        "ready" => Ok(JobStatus::Queued),
        "running" => Ok(JobStatus::Processing),
        other => other.parse(),
    }
}

/// The list for `status IN (..)` that finds the rows in one of `statuses`,
/// whichever version wrote them.
pub(super) fn in_list(statuses: &[JobStatus]) -> String {
    statuses
        .iter()
        .map(|status| match status {
            JobStatus::Queued => "'queued', 'ready'".to_string(),
            JobStatus::Processing => "'processing', 'running'".to_string(),
            other => format!("'{}'", stored(other)),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Converts a database row into a [`Job`] object.
///
/// This function manually extracts the necessary fields from a row to populate a
/// [`Job`] object, shared between the Postgres and `SQLite` backends (their row
/// layouts and column types line up, so the mapping logic is identical).
///
/// **Note:** This function manually extracts values from the database row instead of using
/// the `FromRow` trait, which would require enabling the 'macros' feature in the dependencies.
/// The decision to avoid `FromRow` is made to keep the build smaller and faster, as the 'macros'
/// feature is unnecessary in the current dependency tree.
pub fn to_job<R>(row: &R) -> Result<Job>
where
    R: sqlx::Row,
    for<'a> &'a str: sqlx::ColumnIndex<R>,
    for<'r> String: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> serde_json::Value: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<serde_json::Value>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> chrono::DateTime<chrono::Utc>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<chrono::DateTime<chrono::Utc>>:
        sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<i64>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> i32: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> i64: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<f64>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
    for<'r> Option<String>: sqlx::Decode<'r, R::Database> + sqlx::Type<R::Database>,
{
    let tags_json: Option<serde_json::Value> = row.try_get("tags").unwrap_or_default();
    let tags = tags_json.and_then(|json_val| {
        if json_val.is_array() {
            let tags_vec: Vec<String> =
                serde_json::from_value(json_val).unwrap_or_else(|_| Vec::new());
            if tags_vec.is_empty() {
                None
            } else {
                Some(tags_vec)
            }
        } else {
            None
        }
    });

    Ok(Job {
        id: row.get("id"),
        name: row.get("name"),
        data: task_data(row)?,
        status: parse_status(&row.get::<String, _>("status")).map_err(|err| {
            let status: String = row.get("status");
            tracing::error!(status, err = %err, "Unsupported job status in database");
            Error::string("invalid job status")
        })?,
        run_at: row.get("run_at"),
        interval: row.get("interval"),
        created_at: row.try_get("created_at").unwrap_or_default(),
        updated_at: row.try_get("updated_at").unwrap_or_default(),
        tags,
        priority: row.get("priority"),
        attempts: row
            .try_get::<i64, _>("attempts")
            .ok()
            .or_else(|| row.try_get::<i32, _>("attempts").ok().map(i64::from))
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_default(),
        error_message: row.try_get("last_error").unwrap_or_default(),
        backtrace: row.try_get("backtrace").unwrap_or_default(),
    })
}

#[derive(Debug)]
pub struct RunOpts {
    pub num_workers: u32,
    pub poll_interval_sec: u32,
    /// Opt-in visibility-timeout reaper settings, populated from the queue
    /// config. `None` disables the reaper (default, backward-compatible).
    pub reaper: Option<ReaperConfig>,
    /// Opt-in deletion of finished jobs, populated from the queue config.
    /// `None` keeps every job forever (default, backward-compatible).
    pub retention: Option<RetentionConfig>,
    /// Heartbeat and recovery settings of the worker process.
    pub process: WorkerProcessConfig,
    /// How long running jobs may take to finish once the worker is told to stop.
    pub shutdown_timeout: Duration,
}

/// The id of the worker process a job is claimed under; `None` claims it for no
/// process, and such a job is not recovered.
pub type Claim<'a> = Option<&'a str>;

/// Logs that a job's result was dropped because another worker has the job now.
pub(super) fn taken_over(id: &JobId) {
    tracing::warn!(
        job_id = %id,
        "this worker no longer holds the job, so its result is not recorded"
    );
}

/// Whether a failed statement may well succeed when it is repeated: the
/// connection was lost, or the server is starting, stopping or overloaded.
pub(super) fn is_transient(err: &Error) -> bool {
    let Error::Sqlx(err) = err else {
        return false;
    };
    match err {
        sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::Protocol(_)
        | sqlx::Error::PoolTimedOut
        | sqlx::Error::WorkerCrashed => true,
        sqlx::Error::Database(err) => err.code().is_some_and(|code| {
            // PostgreSQL connection, resource, operator and rollback classes;
            // SQLite's busy and locked, whose extended codes end in the same byte.
            if code.len() == 5 {
                ["08", "53", "57", "40"]
                    .iter()
                    .any(|class| code.starts_with(class))
            } else {
                code.parse::<u32>()
                    .is_ok_and(|code| matches!(code & 0xff, 5 | 6))
            }
        }),
        _ => false,
    }
}

/// Rows a retention sweep deletes per statement, so a large backlog never
/// holds one long lock.
pub const RETENTION_BATCH: i64 = 1000;

/// Deletes finished jobs past their retention age, one status at a time and
/// in batches of [`RETENTION_BATCH`] until a batch comes back short. `delete`
/// removes up to `batch` rows of a status older than `age_days` and returns
/// how many it removed. Returns the total removed.
///
/// # Errors
///
/// Returns the first error `delete` returns.
pub async fn sweep_retention<F, Fut>(config: &RetentionConfig, mut delete: F) -> Result<u64>
where
    F: FnMut(super::JobStatus, i64, i64) -> Fut,
    Fut: std::future::Future<Output = Result<u64>>,
{
    let mut total = 0;
    for (status, age_days) in config.ages() {
        loop {
            let deleted = delete(status.clone(), age_days, RETENTION_BATCH).await?;
            total += deleted;
            if i64::try_from(deleted).unwrap_or(i64::MAX) < RETENTION_BATCH {
                break;
            }
        }
    }
    Ok(total)
}

/// What [`Driver::complete_and_dequeue`] did.
#[derive(Debug)]
pub enum Completed {
    /// Completed the job. The next one is still to be claimed.
    Only,
    /// Completed the job and claimed the next one, if there is one.
    AndClaimed(Option<Box<Job>>),
}

/// Abstracts the backend-coupled operations of the SQL-based job queue
/// providers (Postgres, `SQLite`) so that [`JobRegistry::run`] can be shared
/// between them.
///
/// Every write after `dequeue` names the claim it was made under. It changes
/// nothing when the job is no longer held under that claim, because the process
/// was taken for dead and the job went to another worker.
pub trait Driver: Send + Sync + 'static {
    type Pool: Clone + Send + Sync + 'static;

    fn idle_count(pool: &Self::Pool) -> usize;

    fn dequeue(
        pool: &Self::Pool,
        tags: &[String],
        claim: Claim<'_>,
    ) -> impl std::future::Future<Output = crate::Result<Option<Job>>> + Send;

    fn complete_job(
        pool: &Self::Pool,
        id: &JobId,
        interval: Option<i64>,
        claim: Claim<'_>,
    ) -> impl std::future::Future<Output = crate::Result<()>> + Send;

    /// Completes `job`, and where one statement can do both, claims the next job.
    fn complete_and_dequeue(
        pool: &Self::Pool,
        job: &Job,
        _tags: &[String],
        claim: Claim<'_>,
    ) -> impl std::future::Future<Output = crate::Result<Completed>> + Send {
        async move {
            Self::complete_job(pool, &job.id, job.interval, claim).await?;
            Ok(Completed::Only)
        }
    }

    fn fail_job(
        pool: &Self::Pool,
        id: &JobId,
        error: &crate::Error,
        claim: Claim<'_>,
    ) -> impl std::future::Future<Output = crate::Result<()>> + Send;

    /// Counts one more failed attempt for a job, keeps why it failed and
    /// returns the new count.
    fn record_attempt(
        pool: &Self::Pool,
        id: &JobId,
        error: &crate::Error,
        claim: Claim<'_>,
    ) -> impl std::future::Future<Output = crate::Result<u32>> + Send;

    /// Puts a failed job back in the queue to run again at `run_at`.
    fn retry_job(
        pool: &Self::Pool,
        id: &JobId,
        run_at: DateTime<Utc>,
        claim: Claim<'_>,
    ) -> impl std::future::Future<Output = crate::Result<()>> + Send;

    /// Marks a running job as still alive, so the reaper leaves it alone.
    fn heartbeat(
        pool: &Self::Pool,
        id: &JobId,
    ) -> impl std::future::Future<Output = crate::Result<()>> + Send;
}

/// How often a running job reports it is alive when the reaper is on: four
/// heartbeats per reaper age, so a job is only reaped after missing several.
pub(super) fn heartbeat_every(reaper: Option<&ReaperConfig>) -> Option<Duration> {
    let age_secs = u64::try_from(reaper?.age_minutes).unwrap_or(0) * 60;
    Some(Duration::from_secs((age_secs / 4).max(1)))
}

/// Runs `job` to completion, calling [`Driver::heartbeat`] for `id` every
/// `every` while it runs.
pub(super) async fn run_with_heartbeat<D: Driver>(
    pool: &D::Pool,
    id: &JobId,
    every: Duration,
    job: impl std::future::Future<Output = Result<()>>,
) -> Result<()> {
    tokio::pin!(job);
    let mut ticks = tokio::time::interval(every);
    ticks.tick().await; // the first tick fires at once; dequeue just set updated_at
    loop {
        tokio::select! {
            result = &mut job => return result,
            _ = ticks.tick() => {
                if let Err(err) = D::heartbeat(pool, id).await {
                    error!(error = %err, job_id = %id, "Failed to record job heartbeat");
                }
            }
        }
    }
}

/// One worker's hold on a job while it records how the run went.
struct Held<'a, D: Driver> {
    pool: &'a D::Pool,
    job: &'a Job,
    claim: Claim<'a>,
    token: &'a CancellationToken,
}

impl<D: Driver> Held<'_, D> {
    async fn persist<T, F: std::future::Future<Output = Result<T>>>(
        &self,
        write: impl Fn() -> F,
    ) -> Result<T> {
        process::persist(self.token, is_transient, write).await
    }

    async fn complete(&self, tags: &[String]) -> Completed {
        let Self {
            pool, job, claim, ..
        } = *self;
        let mut done = Ok(Completed::Only);
        // A worker that was told to stop takes no more jobs.
        let mut completed = false;
        if !self.token.is_cancelled() {
            match D::complete_and_dequeue(pool, job, tags, claim).await {
                Ok(next) => {
                    completed = true;
                    done = Ok(next);
                }
                Err(err) => {
                    tracing::warn!(error = %err, "could not record a job's result, trying again");
                }
            }
        }
        if !completed {
            done = self
                .persist(|| D::complete_job(pool, &job.id, job.interval, claim))
                .await
                .map(|()| Completed::Only);
        }
        match done {
            Ok(next) => {
                debug!(job_id = %job.id, "Job completed successfully");
                next
            }
            Err(err) => {
                error!(
                    error = %err,
                    job_id = %job.id,
                    job_name = %job.name,
                    "Failed to mark job as completed"
                );
                Completed::Only
            }
        }
    }

    /// Records a failed run: requeues the job with a backoff while `policy` has
    /// retries left, and marks it failed otherwise.
    async fn fail(&self, policy: Option<&RetryPolicy>, err: &Error) {
        let Self {
            pool, job, claim, ..
        } = *self;
        // Every failed run counts, retried or not, so a failed job shows how many
        // runs it took (`jobs show`).
        // Whatever goes wrong here, the job must not stay `processing`.
        let attempts = match self
            .persist(|| D::record_attempt(pool, &job.id, err, claim))
            .await
        {
            Ok(attempts) => Some(attempts),
            Err(record_err) => {
                error!(error = %record_err, job_id = %job.id, "Failed to record job attempt");
                None
            }
        };
        let recorded = if let Some((policy, attempts)) = policy.zip(attempts)
            && attempts <= policy.max_retries
        {
            let delay = chrono::Duration::from_std(policy.delay(attempts))
                .unwrap_or_else(|_| chrono::Duration::hours(1));
            info!(
                job = %job.name,
                job_id = %job.id,
                failed_attempts = attempts,
                max_retries = policy.max_retries,
                wait_seconds = delay.num_seconds(),
                "Retrying job"
            );
            self.persist(|| D::retry_job(pool, &job.id, Utc::now() + delay, claim))
                .await
        } else {
            self.persist(|| D::fail_job(pool, &job.id, err, claim))
                .await
        };
        if let Err(fail_err) = recorded {
            error!(
                error = %fail_err,
                job_id = %job.id,
                job_name = %job.name,
                "Failed to mark job as failed"
            );
        }
    }
}

pub struct JobRegistry {
    handlers: Arc<HashMap<String, JobHandler>>,
    retry_policies: Arc<HashMap<String, RetryPolicy>>,
    errors: Option<ErrorReporter>,
    wake: process::Wake,
}

impl JobRegistry {
    /// Creates a new `JobRegistry`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            handlers: Arc::new(HashMap::new()),
            retry_policies: Arc::new(HashMap::new()),
            errors: None,
            wake: process::Wake::default(),
        }
    }

    /// Sets the retry policy for jobs of worker `name`.
    ///
    /// # Errors
    /// Fails once workers are running
    pub fn set_retry_policy(&mut self, name: String, policy: RetryPolicy) -> Result<()> {
        Arc::get_mut(&mut self.retry_policies)
            .ok_or_else(|| Error::string("cannot set retry policy"))?
            .insert(name, policy);
        Ok(())
    }

    /// Inserts a pre-erased job handler under `name` (see
    /// `erase_job` in the parent module).
    ///
    /// # Errors
    /// Fails if cannot register worker
    pub fn insert_handler(&mut self, name: String, handler: JobHandler) -> Result<()> {
        Arc::get_mut(&mut self.handlers)
            .ok_or_else(|| Error::string("cannot register worker"))?
            .insert(name, handler);
        Ok(())
    }

    /// Sets where failed jobs are reported.
    pub fn report_failures_to(&mut self, errors: ErrorReporter) {
        self.errors = Some(errors);
    }

    /// Returns a reference to the job handlers.
    #[must_use]
    pub fn handlers(&self) -> &Arc<HashMap<String, JobHandler>> {
        &self.handlers
    }

    /// What rouses the workers this registry runs.
    pub(super) fn wake(&self) -> process::Wake {
        self.wake.clone()
    }

    /// Runs the job handlers with the provided number of workers. With a
    /// `process`, workers wait until it is registered and claim jobs under its
    /// id; without one, their jobs are not recovered should the process die.
    #[must_use]
    pub fn run<D: Driver>(
        &self,
        pool: &D::Pool,
        opts: &RunOpts,
        token: &CancellationToken,
        tags: &[String],
        process: Option<&ProcessId>,
    ) -> Vec<JoinHandle<()>> {
        (0..opts.num_workers)
            .map(|idx| {
                let worker = Worker::<D> {
                    idx,
                    pool: pool.clone(),
                    handlers: self.handlers.clone(),
                    retry_policies: self.retry_policies.clone(),
                    errors: self.errors.clone(),
                    wake: self.wake.clone(),
                    token: token.clone(),
                    tags: tags.to_vec(),
                    process: process.cloned(),
                    poll_interval: Duration::from_secs(opts.poll_interval_sec.into()),
                    shutdown_timeout: opts.shutdown_timeout,
                    heartbeat: heartbeat_every(opts.reaper.as_ref()),
                };
                tokio::spawn(worker.run())
            })
            .collect()
    }
}

/// One of the loops that take jobs from the queue and run them.
struct Worker<D: Driver> {
    idx: u32,
    pool: D::Pool,
    handlers: Arc<HashMap<String, JobHandler>>,
    retry_policies: Arc<HashMap<String, RetryPolicy>>,
    errors: Option<ErrorReporter>,
    wake: process::Wake,
    token: CancellationToken,
    tags: Vec<String>,
    process: Option<ProcessId>,
    poll_interval: Duration,
    shutdown_timeout: Duration,
    heartbeat: Option<Duration>,
}

impl<D: Driver> Worker<D> {
    async fn run(mut self) {
        let idx = self.idx;
        let mut claim = None;
        // What the last job's completion claimed, when it did.
        let mut claimed = Completed::Only;
        loop {
            // Check for cancellation before potentially blocking on dequeue. A job claimed already
            // goes back to the queue when the process deregisters.
            if self.token.is_cancelled() {
                trace!(worker_id = idx, "Cancellation received, stopping worker");
                break;
            }
            let job = if let Completed::AndClaimed(job) =
                std::mem::replace(&mut claimed, Completed::Only)
            {
                job
            } else {
                claim = match &mut self.process {
                    Some(process) => match process::registered(process, &self.token).await {
                        Some(id) => Some(id),
                        None => break,
                    },
                    None => None,
                };
                trace!(
                    pool_size = D::idle_count(&self.pool),
                    worker_id = idx,
                    "Connection pool stats"
                );
                match D::dequeue(&self.pool, &self.tags, claim.as_deref()).await {
                    Ok(job) => job.map(Box::new),
                    Err(err) => {
                        error!(error = %err, "Failed to fetch job from queue");
                        None
                    }
                }
            };

            if let Some(job) = job {
                match self.perform(*job, claim.as_deref()).await {
                    Some(next) => claimed = next,
                    None => break,
                }
            } else {
                // Use tokio::select! to wait for interval, a job queued here or cancellation
                tokio::select! {
                    biased;
                    () = self.token.cancelled() => {
                        trace!(worker_id = idx, "Cancellation received during sleep, stopping worker");
                        break;
                    }
                    () = self.wake.queued() => {}
                    () = sleep(self.poll_interval) => {
                        // Interval elapsed, continue loop
                    }
                }
            }
        }
    }

    /// Runs a claimed job and records the result. `None` when the job was
    /// stopped by the shutdown: it is still claimed, and goes back to the queue
    /// when the process deregisters.
    async fn perform(&self, mut job: Job, claim: Claim<'_>) -> Option<Completed> {
        debug!(job_id = %job.id, job_name = %job.name, "Processing job");
        // Nothing but the handler reads the arguments.
        let data = std::mem::take(&mut job.data);
        let request_id = crate::jobs::envelope_request_id(&data).map(ToString::to_string);
        let job = &job;
        let held = Held::<D> {
            pool: &self.pool,
            job,
            claim,
            token: &self.token,
        };
        let execution = Execution {
            name: &job.name,
            id: &job.id,
            // The runs before this one that failed.
            attempt: job.attempts.saturating_add(1),
            request_id: request_id.as_deref(),
        };
        let Some(handler) = self.handlers.get(&job.name) else {
            // Retrying a job no registered job is named after cannot help, so the
            // first failure is final.
            let err = super::unregistered(&job.name);
            execution.failed(self.errors.as_ref(), &err);
            held.fail(None, &err).await;
            return Some(Completed::Only);
        };
        let run = handler(job.id.clone(), data);
        let run = async {
            match self.heartbeat {
                Some(every) => run_with_heartbeat::<D>(&self.pool, &job.id, every, run).await,
                None => run.await,
            }
        };
        match process::run_until_shutdown(run, &self.token, self.shutdown_timeout).await {
            Some(Ok(())) => return Some(held.complete(&self.tags).await),
            Some(Err(err)) => {
                execution.failed(self.errors.as_ref(), &err);
                held.fail(self.retry_policies.get(&job.name), &err).await;
            }
            None => {
                tracing::warn!(
                    job_id = %job.id,
                    job_name = %job.name,
                    "Job did not finish within the shutdown timeout and was stopped"
                );
                return None;
            }
        }
        Some(Completed::Only)
    }
}

impl Default for JobRegistry {
    fn default() -> Self {
        Self::new()
    }
}
