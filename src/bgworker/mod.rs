use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
#[cfg(feature = "cli")]
use clap::ValueEnum;
use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use serde_variant::to_variant_name;
pub mod inspect;
#[cfg(feature = "postgres")]
pub mod pg;
#[cfg(feature = "redis")]
pub mod redis;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod sql;
#[cfg(feature = "sqlite")]
pub mod sqlt;

use tracing::Instrument as _;

#[cfg(feature = "postgres")]
use crate::config::PostgresQueueConfig;
#[cfg(feature = "sqlite")]
use crate::config::SqliteQueueConfig;
use crate::instrumentation;
use crate::{
    app::AppContext,
    config::{self, Config, QueueConfig, RedisQueueConfig, WorkerMode},
    Error, Result,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "cli", derive(ValueEnum))]
#[non_exhaustive]
pub enum JobStatus {
    #[serde(rename = "queued")]
    Queued,
    #[serde(rename = "processing")]
    Processing,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "cancelled")]
    Cancelled,
}

impl std::str::FromStr for JobStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "queued" => Ok(Self::Queued),
            "processing" => Ok(Self::Processing),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(format!("Invalid status: {s}")),
        }
    }
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to_variant_name(self).expect("only enum supported").fmt(f)
    }
}

pub type JobId = String;
pub type JobData = JsonValue;

/// A background job, shared between the SQL-based (Postgres/`SQLite`) and
/// Redis queue providers.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Job {
    pub id: JobId,
    pub name: String,
    #[serde(rename = "task_data")]
    pub data: JobData,
    pub status: JobStatus,
    pub run_at: DateTime<Utc>,
    pub interval: Option<i64>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub priority: i32,
    /// Runs that failed, retried or not. Only the Postgres and `SQLite`
    /// providers count them; on Redis it stays `0`.
    #[serde(default)]
    pub attempts: u32,
    /// Why the last failed run failed, kept across retries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Where the last failure was raised. Only recorded when the error or
    /// panic carried a backtrace (run the worker with `RUST_BACKTRACE=1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backtrace: Option<String>,
}

/// The message and, when it has one, the backtrace of a job's failure.
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
pub(crate) fn error_parts(error: &Error) -> (String, Option<String>) {
    // Postgres stores no NUL byte, in text or JSON.
    let clean = |text: String| text.replace('\0', "\u{fffd}");
    match error {
        Error::WithBacktrace { inner, backtrace } => {
            (clean(inner.to_string()), Some(clean(backtrace.to_string())))
        }
        other => (clean(other.to_string()), None),
    }
}

thread_local! {
    /// The backtrace of the last panic on this thread, for [`run_guarded`].
    static PANIC_BACKTRACE: std::cell::Cell<Option<std::backtrace::Backtrace>> =
        const { std::cell::Cell::new(None) };
}

/// Makes panics keep their backtrace (when `RUST_BACKTRACE` asks for one), so
/// a job that panics records where. The panic hook already set still runs.
fn keep_panic_backtraces() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let backtrace = std::backtrace::Backtrace::capture();
            if backtrace.status() == std::backtrace::BacktraceStatus::Captured {
                PANIC_BACKTRACE.set(Some(backtrace));
            }
            previous(info);
        }));
    });
}

impl Job {
    /// The arguments the job was queued with. For a [`crate::jobs::Job`]
    /// that is what [`crate::jobs::JobArgs::serialize_args`] wrote (a record
    /// as its global id); for a `BackgroundWorker` job, its serialized args.
    /// The error a failed run stored next to them is left out.
    #[must_use]
    pub fn args(&self) -> JsonValue {
        if let Some(arguments) = crate::jobs::envelope_arguments(&self.data) {
            return arguments.clone();
        }
        match &self.data {
            JsonValue::Object(map) if map.contains_key("error") => {
                // Redis wraps non-object args as `{"args": .., "error": ..}`.
                if map.len() == 2
                    && let Some(args) = map.get("args")
                {
                    return args.clone();
                }
                let mut map = map.clone();
                map.remove("error");
                JsonValue::Object(map)
            }
            other => other.clone(),
        }
    }

    /// The message of the error the last failed run ended with, if a run
    /// failed.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.error_message
            .as_deref()
            .or_else(|| self.data.get("error").and_then(JsonValue::as_str))
    }

    /// The queue the job was sent to (Rails' `queue_name`): the one a
    /// [`crate::jobs::Job`] names with `queue()`, else `"default"`.
    #[must_use]
    pub fn queue_name(&self) -> &str {
        crate::jobs::envelope_queue(&self.data).unwrap_or(crate::jobs::DEFAULT_QUEUE)
    }
}

/// Which jobs [`Queue::list_jobs`] returns. Every field left `None` matches
/// every job.
#[derive(Clone, Debug, Default)]
pub struct JobFilter {
    /// Jobs in any of these states.
    pub status: Option<Vec<JobStatus>>,
    /// Jobs on this queue ([`Job::queue_name`]).
    pub queue: Option<String>,
    /// Jobs of this class (the job's or worker's name).
    pub name: Option<String>,
    /// Jobs created at most this many days ago.
    pub age_days: Option<i64>,
    /// At most this many jobs, newest first.
    pub limit: Option<usize>,
}

/// A boxed, type-erased job handler: takes a job's id and data and runs the
/// worker's `perform`, shared between every queue backend's registry.
pub type JobHandler = Box<
    dyn Fn(
            JobId,
            JobData,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), crate::Error>> + Send>>
        + Send
        + Sync,
>;

/// How a queue provider retries a worker's failed jobs. Built from
/// [`BackgroundWorker::max_retries`] and [`BackgroundWorker::retry_backoff`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Retries after the first failure; `0` makes the first failure final.
    pub max_retries: u32,
    /// Delay before the first retry. Each later retry waits twice as long as
    /// the one before it, capped at [`RetryPolicy::MAX_DELAY`].
    pub backoff: std::time::Duration,
}

impl RetryPolicy {
    pub const MAX_DELAY: std::time::Duration = std::time::Duration::from_hours(1);

    /// Delay before retry number `retry` (1-based).
    #[must_use]
    pub fn delay(&self, retry: u32) -> std::time::Duration {
        let factor = 2u32.saturating_pow(retry.saturating_sub(1));
        self.backoff.saturating_mul(factor).min(Self::MAX_DELAY)
    }
}

/// Erases a [`BackgroundWorker`]'s argument type into a [`JobHandler`] that
/// can be stored in a backend's job registry alongside handlers for other,
/// differently-typed workers.
///
/// This closure body used to be duplicated byte-for-byte between the
/// Postgres/`SQLite` registry (`sql.rs`) and the Redis registry (`redis.rs`);
/// it now lives here once.
pub(crate) fn erase_worker<Args, W>(worker: W, scope: JobScope) -> JobHandler
where
    Args: Send + Serialize + Sync + 'static + for<'de> Deserialize<'de>,
    W: BackgroundWorker<Args> + 'static,
{
    let worker = Arc::new(worker);
    let name = job_name::<W>();
    Box::new(move |job_id: JobId, job_data: JobData| {
        let w = worker.clone();
        let scope = scope.clone();
        Box::pin(async move {
            let args = serde_json::from_value::<Args>(job_data)?;
            run_guarded(&scope, || performing(name, &job_id, w.perform(args))).await
        })
            as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), crate::Error>> + Send>>
    })
}

/// Erases a [`crate::jobs::Job`] into a [`JobHandler`]: the handler finds
/// the job's arguments again (loading a record on the app's database) and
/// runs `perform` with `ctx`.
pub(crate) fn erase_job<J: crate::jobs::Job>(ctx: AppContext, scope: JobScope) -> JobHandler {
    let ctx = Arc::new(ctx);
    Box::new(move |job_id: JobId, job_data: JobData| {
        let ctx = ctx.clone();
        let scope = scope.clone();
        Box::pin(async move {
            run_guarded(&scope, || {
                performing(
                    J::job_name(),
                    &job_id,
                    crate::jobs::run_queued::<J>(&ctx, job_data),
                )
            })
            .await
        })
            as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), crate::Error>> + Send>>
    })
}

/// Runs a job inside `scope`, turning a panic into an error so one bad job
/// cannot take its worker down.
async fn run_guarded<F>(scope: &JobScope, make: impl FnOnce() -> F) -> Result<()>
where
    F: std::future::Future<Output = Result<()>>,
{
    keep_panic_backtraces();
    PANIC_BACKTRACE.set(None);
    match std::panic::AssertUnwindSafe(scope.run(make))
        .catch_unwind()
        .await
    {
        Ok(result) => result,
        Err(panic) => {
            let panic_msg = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("Unknown panic occurred");
            tracing::error!(err = panic_msg, "worker panicked");
            let error = Error::string(panic_msg);
            Err(match PANIC_BACKTRACE.take() {
                Some(backtrace) => Error::WithBacktrace {
                    inner: Box::new(error),
                    backtrace: Box::new(backtrace),
                },
                None => error,
            })
        }
    }
}

/// The worker's type name, without its module.
fn job_name<W: ?Sized>() -> &'static str {
    let name = std::any::type_name::<W>();
    name.rsplit("::").next().unwrap_or(name)
}

/// Run a job inside its `perform.job` span, with its statements tagged.
pub(crate) async fn performing<F: std::future::Future>(
    name: &'static str,
    id: &str,
    job: F,
) -> F::Output {
    let span = tracing::info_span!(
        target: "loco_rs::span",
        "perform.job",
        job = name,
        job.id = id,
        otel.kind = "consumer"
    );
    #[cfg(loco_db)]
    let job =
        crate::instrumentation::sql::tagged(crate::instrumentation::sql::Tagged::Job(name), job);
    job.instrument(span).await
}

/// What a queued job runs inside of: the app's clock as the one
/// [`crate::clock::now`] reads, and the app's database as the one loco-orm
/// statements use when none is named (`loco_orm::Current`), once boot has
/// given the queue them ([`Queue::scope_jobs_to`]).
#[derive(Clone, Default)]
pub(crate) struct JobScope {
    clock: Option<crate::clock::Clock>,
    #[cfg(loco_db)]
    db: Option<loco_orm::Db>,
    #[cfg(loco_db)]
    attachments: Option<Arc<crate::attachments::Service>>,
}

impl JobScope {
    async fn run<F: std::future::Future>(&self, make: impl FnOnce() -> F) -> F::Output {
        #[cfg(loco_db)]
        let run = async {
            let run = async {
                match &self.db {
                    Some(db) => db.scope_with(make).await,
                    None => make().await,
                }
            };
            match &self.attachments {
                Some(service) => service.clone().scope(run).await,
                None => run.await,
            }
        };
        #[cfg(not(loco_db))]
        let run = make();
        match &self.clock {
            Some(clock) => clock.scope(run).await,
            None => run.await,
        }
    }
}

/// Object-safe interface implemented by every queue backend (Postgres,
/// `SQLite`, Redis, and the built-in no-op).
///
/// [`Queue`] is a thin newtype wrapper around `Arc<dyn QueueProvider>` that
/// forwards every call here.
#[async_trait]
pub trait QueueProvider: Send + Sync {
    /// Add a job to the queue. See [`Queue::enqueue`] for the full contract.
    ///
    /// # Errors
    /// This function will return an error if the enqueue operation fails.
    async fn enqueue(
        &self,
        class: String,
        queue: Option<String>,
        args: JsonValue,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
    ) -> Result<Option<String>>;

    /// Add multiple jobs to the queue in one batch. See [`Queue::enqueue_batch`]
    /// for the full contract.
    ///
    /// Each entry of `jobs` is one job's serialized arguments paired with its
    /// priority (`None` for the default). `tags` apply to every job.
    ///
    /// The default implementation enqueues jobs one at a time and is NOT
    /// atomic; the built-in Postgres/`SQLite`/Redis providers override it with
    /// a single-transaction (or `MULTI`/`EXEC`) batch so a mid-batch failure
    /// leaves nothing behind.
    ///
    /// # Errors
    /// This function will return an error if the enqueue operation fails.
    async fn enqueue_batch(
        &self,
        class: String,
        queue: Option<String>,
        jobs: Vec<(JsonValue, Option<i32>)>,
        tags: Option<Vec<String>>,
    ) -> Result<Vec<JobId>> {
        let mut ids = Vec::with_capacity(jobs.len());
        for (args, priority) in jobs {
            if let Some(id) = self
                .enqueue(class.clone(), queue.clone(), args, tags.clone(), priority)
                .await?
            {
                ids.push(id);
            }
        }
        Ok(ids)
    }

    /// Add a job that becomes eligible to run at `run_at`. See
    /// [`Queue::enqueue_at`] for the full contract.
    ///
    /// The default implementation enqueues immediately when `run_at` is not
    /// in the future, and otherwise errors so a provider that cannot delay
    /// jobs never silently runs one early. The built-in Postgres, `SQLite`
    /// and Redis providers override it.
    ///
    /// # Errors
    /// Returns an error if the enqueue operation fails, or if `run_at` is in
    /// the future and the provider does not support delayed jobs.
    async fn enqueue_at(
        &self,
        class: String,
        queue: Option<String>,
        args: JsonValue,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        if run_at <= Utc::now() {
            return self.enqueue(class, queue, args, tags, priority).await;
        }
        Err(Error::string(&format!(
            "{} does not support delayed jobs (worker `{class}`)",
            self.describe()
        )))
    }

    /// Adds a job unless a queued job with the same `class` and `key` already
    /// exists, in which case that job's ID is returned and nothing is added.
    /// See [`Queue::enqueue_unique`] for the full contract.
    ///
    /// # Errors
    /// The default implementation always errors: the provider does not
    /// support unique jobs.
    async fn enqueue_unique(
        &self,
        class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        _key: String,
    ) -> Result<Option<String>> {
        Err(Error::string(&format!(
            "{} does not support unique jobs (worker `{class}`)",
            self.describe()
        )))
    }

    /// Registers a pre-erased job handler under `name`.
    ///
    /// # Errors
    /// This function will return an error if it fails to register.
    async fn register_handler(&self, name: String, handler: JobHandler) -> Result<()>;

    /// Sets how failed jobs of worker `name` are retried. Called by
    /// [`Queue::register`] only for workers with
    /// [`BackgroundWorker::max_retries`] above zero.
    ///
    /// # Errors
    /// The default implementation always errors, so a worker that asks for
    /// retries fails at registration instead of silently never retrying.
    async fn set_retry_policy(&self, name: String, _policy: RetryPolicy) -> Result<()> {
        Err(Error::string(&format!(
            "{} does not support automatic retries (worker `{name}`)",
            self.describe()
        )))
    }

    /// Runs the worker loop for this provider.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn run(&self, tags: Vec<String>) -> Result<()>;

    /// Runs the setup of this provider.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn setup(&self) -> Result<()>;

    /// Clears all jobs from this provider.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn clear(&self) -> Result<()>;

    /// Pings this provider.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn ping(&self) -> Result<()>;

    /// Retrieves jobs from this provider, optionally filtered.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn get_jobs(
        &self,
        status: Option<&Vec<JobStatus>>,
        age_days: Option<i64>,
    ) -> Result<Vec<Job>>;

    /// The job with this id, in any state, or `None`.
    ///
    /// The default implementation scans [`QueueProvider::get_jobs`].
    ///
    /// # Errors
    /// This function will return an error if reading the jobs fails.
    async fn get_job(&self, id: &str) -> Result<Option<Job>> {
        Ok(self
            .get_jobs(None, None)
            .await?
            .into_iter()
            .find(|job| job.id == id))
    }

    /// Cancels queued jobs by name.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn cancel_jobs_by_name(&self, name: &str) -> Result<()>;

    /// Clears jobs matching any of the given statuses.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn clear_by_status(&self, status: Vec<JobStatus>) -> Result<()>;

    /// Clears jobs older than `age_days`, optionally filtered by status.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn clear_jobs_older_than(
        &self,
        age_days: i64,
        status: Option<&Vec<JobStatus>>,
    ) -> Result<()>;

    /// Requeues jobs stuck in processing for longer than `age_minutes`.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn requeue(&self, age_minutes: &i64) -> Result<()>;

    /// Moves failed jobs back to [`JobStatus::Queued`], returning how many
    /// moved. With `id`, only that job; without, every failed job.
    ///
    /// Distinct from [`Queue::requeue`], which rescues jobs stranded in
    /// [`JobStatus::Processing`] by a crashed worker and cannot touch a failed
    /// one. Without this, a failed job is terminal: there is no automatic retry
    /// in any driver, so an operator's only recourse was to dump and re-import.
    ///
    /// # Errors
    /// This function will return an error if it fails.
    async fn retry_failed(&self, id: Option<&str>) -> Result<u64>;

    /// A short, human-readable description of this provider.
    fn describe(&self) -> String;

    /// Signals this provider's worker loop to stop.
    ///
    /// # Errors
    /// Does not currently return an error, but implementations might, so
    /// using Result here as return type.
    fn shutdown(&self) -> Result<()>;
}

/// Process worker task handles and handle any errors.
///
/// Shared by every backend's [`QueueProvider::run`] implementation.
///
/// # Errors
/// This function will return an error if a worker task fails to join
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
pub(crate) async fn process_worker_handles(
    handles: Vec<tokio::task::JoinHandle<()>>,
) -> Result<()> {
    let handle_count = handles.len();
    tracing::debug!(worker_count = handle_count, "Processing worker handles");

    for (index, handle) in handles.into_iter().enumerate() {
        if let Err(e) = handle.await {
            if e.is_cancelled() {
                tracing::debug!(
                    worker_index = index,
                    "Worker task cancelled during shutdown"
                );
            } else if e.is_panic() {
                tracing::error!(worker_index = index, "Worker task panicked");
                std::panic::resume_unwind(e.into_panic());
            } else {
                tracing::error!(worker_index = index, error = ?e, "Worker task failed to join");
                return Err(crate::Error::Worker(format!("Worker join error: {e}")));
            }
        }
    }
    tracing::info!(
        worker_count = handle_count,
        "All worker tasks finished successfully"
    );
    Ok(())
}

/// No-op queue provider used when no queue backend is configured (or none
/// was compiled in). Reproduces the old `Queue` enum's `None`/`_` match-arm
/// behavior exactly, method for method.
struct NoopQueue;

#[async_trait]
impl QueueProvider for NoopQueue {
    async fn enqueue(
        &self,
        _class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
    ) -> Result<Option<String>> {
        Ok(None)
    }

    async fn enqueue_at(
        &self,
        _class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        _run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        Ok(None)
    }

    async fn enqueue_unique(
        &self,
        _class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        _key: String,
    ) -> Result<Option<String>> {
        Ok(None)
    }

    async fn register_handler(&self, _name: String, _handler: JobHandler) -> Result<()> {
        Ok(())
    }

    async fn set_retry_policy(&self, _name: String, _policy: RetryPolicy) -> Result<()> {
        Ok(())
    }

    async fn run(&self, _tags: Vec<String>) -> Result<()> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Ok(())
    }

    async fn setup(&self) -> Result<()> {
        Ok(())
    }

    async fn clear(&self) -> Result<()> {
        Ok(())
    }

    async fn ping(&self) -> Result<()> {
        Ok(())
    }

    async fn get_jobs(
        &self,
        _status: Option<&Vec<JobStatus>>,
        _age_days: Option<i64>,
    ) -> Result<Vec<Job>> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Err(Error::string("provider not configured"))
    }

    async fn cancel_jobs_by_name(&self, _name: &str) -> Result<()> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Err(Error::string("provider not configured"))
    }

    async fn clear_by_status(&self, _status: Vec<JobStatus>) -> Result<()> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Err(Error::string("provider not configured"))
    }

    async fn clear_jobs_older_than(
        &self,
        _age_days: i64,
        _status: Option<&Vec<JobStatus>>,
    ) -> Result<()> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Err(Error::string("provider not configured"))
    }

    async fn requeue(&self, _age_minutes: &i64) -> Result<()> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Err(Error::string("provider not configured"))
    }

    async fn retry_failed(&self, _id: Option<&str>) -> Result<u64> {
        tracing::error!(
            "No queue provider is configured: compile with at least one queue provider feature"
        );
        Err(Error::string("provider not configured"))
    }

    fn describe(&self) -> String {
        "no queue".to_string()
    }

    fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

/// A handle to a background job queue.
///
/// Newtype facade over `Arc<dyn QueueProvider>`: every operation is a thin
/// delegate to the configured provider (Postgres, `SQLite`, Redis, or
/// [`Queue::empty`]'s no-op).
pub struct Queue(
    Arc<dyn QueueProvider>,
    /// The clock and database jobs registered from now on run scoped to.
    std::sync::OnceLock<JobScope>,
);

impl Queue {
    /// Wraps a third-party (or built-in) [`QueueProvider`] as a [`Queue`].
    #[must_use]
    pub fn from_provider(provider: Arc<dyn QueueProvider>) -> Self {
        Self(provider, std::sync::OnceLock::new())
    }

    /// A [`Queue`] with no configured provider. Replaces the old
    /// `Queue::None` enum variant.
    #[must_use]
    pub fn empty() -> Self {
        Self(Arc::new(NoopQueue), std::sync::OnceLock::new())
    }

    /// Runs every job of a worker registered from now on with `ctx`'s clock
    /// as the one [`crate::clock::now`] reads and `ctx`'s database as the one
    /// loco-orm statements use when none is named. Boot calls it before any
    /// worker registers; only the first call counts.
    pub(crate) fn scope_jobs_to(&self, ctx: &AppContext) {
        let _ = self.1.set(JobScope {
            clock: Some(ctx.clock.clone()),
            #[cfg(loco_db)]
            db: Some(ctx.db.clone()),
            #[cfg(loco_db)]
            attachments: Some(Arc::new(crate::attachments::Service::of(ctx))),
        });
    }

    /// What a job registered now runs inside of.
    pub(crate) fn job_scope(&self) -> JobScope {
        self.1.get().cloned().unwrap_or_default()
    }

    /// Add a job to the queue.
    ///
    /// Returns the job ID when the configured provider supports it
    /// (`Some(String)` for Redis / `PostgreSQL` / `SQLite`), or `None` when no
    /// queue provider is configured.
    ///
    /// # Errors
    ///
    /// This function will return an error if the enqueue operation fails.
    ///
    /// Priority semantics for all queue backends:
    /// - Higher value means higher urgency.
    /// - Valid range is full `i32` (`-2_147_483_648..=2_147_483_647`).
    /// - Ties are resolved by earlier `run_at`, then by stable job id ordering.
    pub async fn enqueue<A: Serialize + Send + Sync>(
        &self,
        class: String,
        queue: Option<String>,
        args: A,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
    ) -> Result<Option<String>> {
        tracing::debug!(worker = class, queue = ?queue, tags = ?tags, "Enqueuing background job");
        self.0
            .enqueue(class, queue, serde_json::to_value(args)?, tags, priority)
            .await
    }

    /// Add multiple jobs to the queue in a single batch operation, returning
    /// the assigned job IDs (empty when no provider is configured).
    ///
    /// This reduces round trips compared to calling [`Queue::enqueue`] in a
    /// loop — dispatchers that fan out hundreds of jobs (e.g. a notification
    /// generator) otherwise pay one INSERT per job. The built-in providers
    /// enqueue the whole batch atomically: either every job is enqueued or
    /// none are, so a failed batch is safe to retry without duplicating jobs.
    ///
    /// Each entry of `jobs` is one job's arguments paired with its priority
    /// (`None` for the default); priority semantics match [`Queue::enqueue`].
    /// `tags` apply to every job in the batch. The returned IDs are in the
    /// same order as `jobs`.
    ///
    /// # Errors
    ///
    /// This function will return an error if serialization or the enqueue
    /// operation fails.
    pub async fn enqueue_batch<A: Serialize + Send + Sync>(
        &self,
        class: String,
        queue: Option<String>,
        jobs: Vec<(A, Option<i32>)>,
        tags: Option<Vec<String>>,
    ) -> Result<Vec<JobId>> {
        if jobs.is_empty() {
            return Ok(Vec::new());
        }
        tracing::debug!(
            worker = class,
            queue = ?queue,
            tags = ?tags,
            count = jobs.len(),
            "Batch enqueueing background jobs"
        );
        // Serialize every payload up front; a failure is surfaced before
        // anything is enqueued rather than silently enqueuing a null payload.
        let jobs = jobs
            .into_iter()
            .map(|(args, priority)| Ok((serde_json::to_value(args)?, priority)))
            .collect::<Result<Vec<_>>>()?;
        self.0.enqueue_batch(class, queue, jobs, tags).await
    }

    /// Register a worker
    ///
    /// # Errors
    ///
    /// This function will return an error if fails
    pub async fn register<
        A: Serialize + Send + Sync + 'static + for<'de> serde::Deserialize<'de>,
        W: BackgroundWorker<A> + 'static,
    >(
        &self,
        worker: W,
    ) -> Result<()> {
        tracing::info!(worker = W::class_name(), "Registering background worker");
        crate::doctor::record_worker(std::any::type_name::<W>());
        let name = W::class_name();
        let handler = erase_worker(worker, self.job_scope());
        self.0.register_handler(name.clone(), handler).await?;
        if W::max_retries() > 0 {
            let policy = RetryPolicy {
                max_retries: W::max_retries(),
                backoff: W::retry_backoff(),
            };
            self.0.set_retry_policy(name, policy).await?;
        }
        Ok(())
    }

    /// Register a worker with a retry policy decided at runtime (for example
    /// read from config) instead of by [`BackgroundWorker::max_retries`].
    ///
    /// Best effort: on a provider without automatic retries this logs a
    /// warning and the worker's jobs run once, rather than failing boot the
    /// way [`Queue::register`] does for a worker whose `max_retries` is set.
    /// Meant for framework-provided workers that every app registers.
    ///
    /// # Errors
    ///
    /// This function will return an error if registering the handler fails.
    pub async fn register_with_retry_policy<
        A: Serialize + Send + Sync + 'static + for<'de> serde::Deserialize<'de>,
        W: BackgroundWorker<A> + 'static,
    >(
        &self,
        worker: W,
        policy: RetryPolicy,
    ) -> Result<()> {
        tracing::info!(worker = W::class_name(), "Registering background worker");
        crate::doctor::record_worker(std::any::type_name::<W>());
        let name = W::class_name();
        self.0
            .register_handler(name.clone(), erase_worker(worker, self.job_scope()))
            .await?;
        if policy.max_retries > 0
            && let Err(err) = self.0.set_retry_policy(name.clone(), policy).await
        {
            tracing::warn!(
                worker = name,
                err = err.to_string(),
                "queue provider does not retry; jobs run once"
            );
        }
        Ok(())
    }

    /// Add a job that becomes eligible to run at `run_at`.
    ///
    /// Same contract as [`Queue::enqueue`], except the job is invisible to
    /// workers until `run_at`. A `run_at` in the past means "now". Returns
    /// `None` when no queue provider is configured.
    ///
    /// # Errors
    ///
    /// This function will return an error if the enqueue operation fails, or
    /// if `run_at` is in the future and the provider does not support
    /// delayed jobs.
    pub async fn enqueue_at<A: Serialize + Send + Sync>(
        &self,
        class: String,
        queue: Option<String>,
        args: A,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        tracing::debug!(worker = class, queue = ?queue, tags = ?tags, %run_at, "Enqueuing delayed background job");
        self.0
            .enqueue_at(
                class,
                queue,
                serde_json::to_value(args)?,
                tags,
                priority,
                run_at,
            )
            .await
    }

    /// Add a job unless one with the same `class` and `key` is already
    /// queued; then return the queued job's ID and add nothing.
    ///
    /// Only jobs still waiting count. Once a worker picks the job up, the
    /// next call with the same key adds a new job. A burst of events that
    /// each ask for the same follow-up work (e.g. "re-sync account 42")
    /// therefore collapses into one queued job, and an event that arrives
    /// while that job runs still gets a run after it.
    ///
    /// Supported by the Postgres and `SQLite` providers.
    ///
    /// # Errors
    ///
    /// This function will return an error if the enqueue operation fails, or
    /// if the provider does not support unique jobs.
    pub async fn enqueue_unique<A: Serialize + Send + Sync>(
        &self,
        class: String,
        queue: Option<String>,
        args: A,
        tags: Option<Vec<String>>,
        priority: Option<i32>,
        key: String,
    ) -> Result<Option<String>> {
        tracing::debug!(worker = class, queue = ?queue, tags = ?tags, key, "Enqueuing unique background job");
        self.0
            .enqueue_unique(
                class,
                queue,
                serde_json::to_value(args)?,
                tags,
                priority,
                key,
            )
            .await
    }

    /// Runs the worker loop for this [`Queue`].
    ///
    /// # Errors
    ///
    /// This function will return an error if fails
    pub async fn run(&self, tags: Vec<String>) -> Result<()> {
        tracing::info!("Starting background job processing");
        self.0.run(tags).await
    }

    /// Runs the setup of this [`Queue`].
    ///
    /// # Errors
    ///
    /// This function will return an error if fails
    pub async fn setup(&self) -> Result<()> {
        self.0.setup().await
    }

    /// Performs clear on this [`Queue`].
    ///
    /// # Errors
    ///
    /// This function will return an error if fails
    pub async fn clear(&self) -> Result<()> {
        tracing::info!("Clearing all jobs from queue");
        self.0.clear().await
    }

    /// Returns a ping of this [`Queue`].
    ///
    /// # Errors
    ///
    /// This function will return an error if fails
    pub async fn ping(&self) -> Result<()> {
        tracing::trace!("Pinging job queue");
        self.0.ping().await
    }

    #[must_use]
    pub fn describe(&self) -> String {
        self.0.describe()
    }

    /// # Errors
    ///
    /// Does not currently return an error, but the postgres or other future
    /// queue implementations might, so using Result here as return type.
    pub fn shutdown(&self) -> Result<()> {
        tracing::info!("Shutting down background job processing");
        self.0.shutdown()
    }

    /// The jobs in any of `status` (all states when `None`), created at most
    /// `age_days` ago (any age when `None`).
    ///
    /// # Errors
    ///
    /// When the provider cannot read its jobs, or none is configured.
    pub async fn get_jobs(
        &self,
        status: Option<&Vec<JobStatus>>,
        age_days: Option<i64>,
    ) -> Result<Vec<Job>> {
        tracing::info!(status = ?status, age_days = ?age_days, "Retrieving jobs");
        self.0.get_jobs(status, age_days).await
    }

    /// The jobs `filter` selects, newest first: what `jobs list` shows. Each
    /// carries its id, class, state, [`Job::args`], [`Job::attempts`] and
    /// [`Job::last_error`].
    ///
    /// # Errors
    ///
    /// When the provider cannot read its jobs, or none is configured.
    pub async fn list_jobs(&self, filter: &JobFilter) -> Result<Vec<Job>> {
        let mut jobs = self
            .0
            .get_jobs(filter.status.as_ref(), filter.age_days)
            .await?;
        jobs.retain(|job| {
            filter.name.as_deref().is_none_or(|name| job.name == name)
                && filter
                    .queue
                    .as_deref()
                    .is_none_or(|queue| job.queue_name() == queue)
        });
        jobs.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        if let Some(limit) = filter.limit {
            jobs.truncate(limit);
        }
        Ok(jobs)
    }

    /// The job with this id, in any state, or `None`: what `jobs show`
    /// shows.
    ///
    /// # Errors
    ///
    /// When the provider cannot read its jobs, or none is configured.
    pub async fn get_job(&self, id: &str) -> Result<Option<Job>> {
        self.0.get_job(id).await
    }

    /// Registers the [`crate::jobs::Job`] `J` so this queue's workers can run
    /// it. `Hooks::jobs` lists the jobs; boot calls this for each.
    ///
    /// # Errors
    ///
    /// When the provider refuses the handler, or `J` asks for retries the
    /// provider cannot do.
    pub async fn register_job<J: crate::jobs::Job>(&self, ctx: &AppContext) -> Result<()> {
        let name = J::job_name().to_string();
        tracing::info!(job = name, "Registering job");
        crate::doctor::record_worker(std::any::type_name::<J>());
        let handler = erase_job::<J>(ctx.clone(), self.job_scope());
        self.0.register_handler(name.clone(), handler).await?;
        if J::max_retries() > 0 {
            let policy = RetryPolicy {
                max_retries: J::max_retries(),
                backoff: J::retry_backoff(),
            };
            self.0.set_retry_policy(name, policy).await?;
        }
        Ok(())
    }

    /// Cancels jobs based on the given job name for the configured queue provider.
    ///
    /// # Errors
    /// - If no queue provider is configured, it will return an error indicating the lack of configuration.
    /// - If the Redis provider is selected, it will return an error stating that cancellation is not supported.
    /// - Any error in the underlying provider's cancellation logic will propagate from the respective function.
    ///
    pub async fn cancel_jobs(&self, job_name: &str) -> Result<()> {
        tracing::info!(job_name = job_name, "Cancelling jobs by name");
        self.0.cancel_jobs_by_name(job_name).await
    }

    /// Clears jobs older than a specified number of days for the configured queue provider.
    ///
    /// # Errors
    /// - If no queue provider is configured, it will return an error indicating the lack of configuration.
    /// - If the Redis provider is selected, it will return an error stating that clearing jobs is not supported.
    /// - Any error in the underlying provider's job clearing logic will propagate from the respective function.
    ///
    pub async fn clear_jobs_older_than(
        &self,
        age_days: i64,
        status: &Vec<JobStatus>,
    ) -> Result<()> {
        tracing::info!(age_days = age_days, status = ?status, "Clearing older jobs");
        self.0.clear_jobs_older_than(age_days, Some(status)).await
    }

    /// Clears jobs based on their status for the configured queue provider.
    ///
    /// # Errors
    /// - If no queue provider is configured, it will return an error indicating the lack of configuration.
    /// - If the Redis provider is selected, it will return an error stating that clearing jobs is not supported.
    /// - Any error in the underlying provider's job clearing logic will propagate from the respective function.
    pub async fn clear_by_status(&self, status: Vec<JobStatus>) -> Result<()> {
        tracing::info!(status = ?status, "Clearing jobs by status");
        self.0.clear_by_status(status).await
    }

    /// Requeued job with the given minutes ages.
    ///
    /// # Errors
    /// - If no queue provider is configured, it will return an error indicating the lack of configuration.
    /// - If the Redis provider is selected, it will return an error stating that clearing jobs is not supported.
    /// - Any error in the underlying provider's job clearing logic will propagate from the respective function.
    pub async fn requeue(&self, age_minutes: &i64) -> Result<()> {
        tracing::info!(age_minutes = age_minutes, "Requeuing stale jobs");
        self.0.requeue(age_minutes).await
    }

    /// Moves failed jobs back to [`JobStatus::Queued`], returning how many
    /// moved. With `id`, only that job; without, every failed job.
    ///
    /// # Errors
    /// - If no queue provider is configured, it will return an error indicating the lack of configuration.
    /// - Any error in the underlying provider's retry logic will propagate from the respective function.
    pub async fn retry_failed(&self, id: Option<&str>) -> Result<u64> {
        tracing::info!(job_id = ?id, "Retrying failed jobs");
        self.0.retry_failed(id).await
    }

    /// Dumps the list of jobs to a YAML-compatible JSON file at the specified path.
    ///
    /// This function retrieves jobs from the queue, optionally filtered by their
    /// status, and writes the job data as JSON, a subset of YAML. This preserves
    /// numeric payloads when `serde_json/arbitrary_precision` is enabled. The
    /// `.yaml` extension is retained for compatibility with existing tooling.
    ///
    /// # Errors
    /// - If the specified path cannot be created, an error will be returned.
    /// - If the job retrieval or JSON serialization fails, an error will be returned.
    /// - If there is an issue creating the dump file, an error will be returned
    pub async fn dump(
        &self,
        path: &Path,
        status: Option<&Vec<JobStatus>>,
        age_days: Option<i64>,
    ) -> Result<PathBuf> {
        tracing::info!(path = %path.display(), status = ?status, age_days = ?age_days, "Dumping jobs to file");

        if !path.exists() {
            tracing::debug!(path = %path.display(), "Directory does not exist, creating...");
            std::fs::create_dir_all(path)?;
        }

        let dump_file = path.join(format!(
            "loco-dump-jobs-{}.yaml",
            chrono::Utc::now().format("%Y-%m-%d-%H-%M-%S")
        ));

        let jobs = self.get_jobs(status, age_days).await?;

        let data = serde_json::to_vec_pretty(&jobs)?;
        let mut file = File::create(&dump_file)?;
        file.write_all(&data)?;

        tracing::info!(file = %dump_file.display(), "Jobs successfully dumped to file");
        Ok(dump_file)
    }

    /// Imports jobs from a JSON or legacy YAML file into the configured queue provider.
    ///
    /// This function reads job data from a file located at the specified `path` and imports
    /// the jobs into the queue.
    ///
    /// # Errors
    /// - If there is an issue opening, reading, or deserializing the file, an error will be returned.
    /// - If any issues occur while enqueuing the jobs, the function will return an error.
    pub async fn import(&self, path: &Path) -> Result<()> {
        tracing::info!(path = %path.display(), "Importing jobs from file");

        // Read the file asynchronously rather than blocking the runtime on a
        // synchronous `File`/`from_reader`.
        let import_bytes = tokio::fs::read(path).await?;
        let jobs: Vec<Job> = match serde_json::from_slice(&import_bytes) {
            Ok(jobs) => jobs,
            Err(_) => serde_yaml::from_slice(&import_bytes)?,
        };
        for job in jobs {
            self.enqueue(
                job.name.clone(),
                None,
                job.data,
                job.tags.clone(),
                Some(job.priority),
            )
            .await?;
        }

        Ok(())
    }
}

#[async_trait]
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a `BackgroundWorker<{A}>`",
    label = "this type must implement `BackgroundWorker` for this args type",
    note = "generate one with `cargo loco generate worker <name>`; the args type must be `Serialize + DeserializeOwned + Send + Sync + 'static`"
)]
pub trait BackgroundWorker<A: Send + Sync + serde::Serialize + 'static>: Send + Sync {
    /// If you have a specific queue
    /// in mind and the provider supports custom / priority queues, make your
    /// worker return it. Otherwise, return `None`.
    #[must_use]
    fn queue() -> Option<String> {
        None
    }

    /// Specifies tags associated with this worker. Workers might only process jobs
    /// matching specific tags during startup.
    #[must_use]
    fn tags() -> Vec<String> {
        Vec::new()
    }

    /// How many times a queue provider re-runs a failed job before marking it
    /// failed. `0` (the default) makes the first failure final. Only the
    /// Postgres and `SQLite` providers retry; registering a worker with
    /// retries on another provider is an error. Retries apply in
    /// `BackgroundQueue` mode only.
    #[must_use]
    fn max_retries() -> u32 {
        0
    }

    /// Delay before the first retry; each later retry waits twice as long,
    /// up to an hour. See [`BackgroundWorker::max_retries`].
    #[must_use]
    fn retry_backoff() -> std::time::Duration {
        std::time::Duration::from_secs(5)
    }

    fn build(ctx: &AppContext) -> Self;
    #[must_use]
    fn class_name() -> String
    where
        Self: Sized,
    {
        use heck::ToUpperCamelCase;
        let type_name = std::any::type_name::<Self>();
        let name = type_name.split("::").last().unwrap_or(type_name);
        name.to_upper_camel_case()
    }
    /// Enqueue (or run) the job at the default priority and return its ID.
    ///
    /// Convenience wrapper over [`BackgroundWorker::perform_later_with_priority`]
    /// with no explicit priority.
    async fn perform_later(ctx: &AppContext, args: A) -> crate::Result<String>
    where
        Self: Sized,
    {
        Self::perform_later_with_priority(ctx, args, None).await
    }

    /// Enqueue the job unless one with the same `key` is already waiting, and
    /// return the ID of whichever job is queued. See [`Queue::enqueue_unique`]
    /// for which jobs count as duplicates.
    ///
    /// In `ForegroundBlocking` and `BackgroundAsync` modes nothing is queued,
    /// so the job runs as with [`BackgroundWorker::perform_later`].
    ///
    /// # Errors
    ///
    /// Same as [`BackgroundWorker::perform_later_with_priority`], plus an
    /// error when the queue provider does not support unique jobs.
    async fn perform_later_unique(ctx: &AppContext, args: A, key: String) -> crate::Result<String>
    where
        Self: Sized,
    {
        if !matches!(ctx.config.workers.mode, WorkerMode::BackgroundQueue) {
            return Self::perform_later(ctx, args).await;
        }
        let described = instrumentation::describe_job(&Self::class_name(), &args);
        let Some(p) = &ctx.queue_provider else {
            return Err(Error::QueueProviderMissing);
        };
        let tags = Self::tags();
        let tags_option = if tags.is_empty() { None } else { Some(tags) };
        let id = p
            .enqueue_unique(
                Self::class_name(),
                Self::queue(),
                args,
                tags_option,
                None,
                key,
            )
            .await?;
        instrumentation::job_enqueued(described);
        Ok(id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()))
    }

    /// Enqueue the job to run after `delay` and return its ID.
    ///
    /// See [`BackgroundWorker::perform_at`] for how each worker mode behaves.
    ///
    /// # Errors
    ///
    /// Same as [`BackgroundWorker::perform_at`], plus an error when
    /// `now + delay` overflows the representable time range.
    async fn perform_in(
        ctx: &AppContext,
        args: A,
        delay: std::time::Duration,
    ) -> crate::Result<String>
    where
        Self: Sized,
    {
        let run_at = chrono::Duration::from_std(delay)
            .ok()
            .and_then(|d| Utc::now().checked_add_signed(d))
            .ok_or_else(|| Error::string("perform_in: delay is out of range"))?;
        Self::perform_at(ctx, args, run_at).await
    }

    /// Enqueue the job to run at `run_at` and return its ID. A `run_at` in
    /// the past means "now".
    ///
    /// - `BackgroundQueue`: the job is stored with `run_at` and picked up by
    ///   a worker once due (durable).
    /// - `ForegroundBlocking`: the job runs immediately and the delay is
    ///   ignored, so tests observe the side effect synchronously.
    /// - `BackgroundAsync`: the job runs in-process after sleeping until
    ///   `run_at`. Like `perform_later` in this mode it is not durable and is
    ///   lost on restart.
    ///
    /// # Errors
    ///
    /// Returns [`Error::QueueProviderMissing`] when `BackgroundQueue` mode is
    /// selected but no queue provider is populated, the provider's enqueue
    /// error (including "does not support delayed jobs"), or, in
    /// `ForegroundBlocking` mode, the job's own error.
    async fn perform_at(ctx: &AppContext, args: A, run_at: DateTime<Utc>) -> crate::Result<String>
    where
        Self: Sized,
    {
        let described = instrumentation::describe_job(&Self::class_name(), &args);
        let job_id = match &ctx.config.workers.mode {
            WorkerMode::BackgroundQueue => {
                let Some(p) = &ctx.queue_provider else {
                    return Err(Error::QueueProviderMissing);
                };
                let tags = Self::tags();
                let tags_option = if tags.is_empty() { None } else { Some(tags) };
                p.enqueue_at(
                    Self::class_name(),
                    Self::queue(),
                    args,
                    tags_option,
                    None,
                    run_at,
                )
                .await?
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
            }
            WorkerMode::ForegroundBlocking => {
                tracing::debug!(
                    worker = Self::class_name(),
                    %run_at,
                    "delay_ignored: running delayed job immediately in foreground mode"
                );
                let run = || async move {
                    performing(job_name::<Self>(), "inline", Self::build(ctx).perform(args)).await
                };
                ctx.db_scope_if_unscoped(run).await?;
                uuid::Uuid::new_v4().to_string()
            }
            WorkerMode::BackgroundAsync => {
                let dx = ctx.clone();
                tokio::spawn(async move {
                    if let Ok(wait) = (run_at - Utc::now()).to_std() {
                        tokio::time::sleep(wait).await;
                    }
                    let run = || async {
                        performing(job_name::<Self>(), "async", Self::build(&dx).perform(args))
                            .await
                    };
                    if let Err(err) = dx.db_scope(run).await {
                        tracing::error!(err = err.to_string(), "worker failed to perform job");
                    }
                });
                uuid::Uuid::new_v4().to_string()
            }
        };
        instrumentation::job_enqueued(described);
        Ok(job_id)
    }

    /// Enqueue (or run) the job with an explicit priority and return its ID.
    ///
    /// In `BackgroundQueue` mode the ID is the one assigned by the queue
    /// provider. In foreground/async modes a fresh ID is generated so callers
    /// always get a stable handle back. Higher `priority` values are dequeued
    /// first (see [`Queue::enqueue`]).
    ///
    /// # Errors
    ///
    /// Returns [`Error::QueueProviderMissing`] when `BackgroundQueue` mode is
    /// selected but no queue provider is populated in the context — the job
    /// is not run and no ID is fabricated for it. Otherwise returns the
    /// provider's enqueue error, or (in `ForegroundBlocking` mode) the
    /// job's own error.
    async fn perform_later_with_priority(
        ctx: &AppContext,
        args: A,
        priority: Option<i32>,
    ) -> crate::Result<String>
    where
        Self: Sized,
    {
        let described = instrumentation::describe_job(&Self::class_name(), &args);
        let job_id = match &ctx.config.workers.mode {
            WorkerMode::BackgroundQueue => {
                if let Some(p) = &ctx.queue_provider {
                    let tags = Self::tags();
                    let tags_option = if tags.is_empty() { None } else { Some(tags) };
                    p.enqueue(
                        Self::class_name(),
                        Self::queue(),
                        args,
                        tags_option,
                        priority,
                    )
                    .await?
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
                } else {
                    return Err(Error::QueueProviderMissing);
                }
            }
            WorkerMode::ForegroundBlocking => {
                let run = || async move {
                    performing(job_name::<Self>(), "inline", Self::build(ctx).perform(args)).await
                };
                ctx.db_scope_if_unscoped(run).await?;
                uuid::Uuid::new_v4().to_string()
            }
            WorkerMode::BackgroundAsync => {
                let dx = ctx.clone();
                tokio::spawn(async move {
                    let run = || async {
                        performing(job_name::<Self>(), "async", Self::build(&dx).perform(args))
                            .await
                    };
                    if let Err(err) = dx.db_scope(run).await {
                        tracing::error!(err = err.to_string(), "worker failed to perform job");
                    }
                });
                uuid::Uuid::new_v4().to_string()
            }
        };
        instrumentation::job_enqueued(described);
        Ok(job_id)
    }

    /// Enqueue (or run) multiple jobs at once at the default priority and
    /// return their IDs, in the same order as `args_list`.
    ///
    /// Convenience wrapper over
    /// [`BackgroundWorker::perform_all_later_with_priority`] with no explicit
    /// priority for any job.
    async fn perform_all_later(ctx: &AppContext, args_list: Vec<A>) -> crate::Result<Vec<String>>
    where
        Self: Sized,
    {
        let jobs = args_list.into_iter().map(|args| (args, None)).collect();
        Self::perform_all_later_with_priority(ctx, jobs).await
    }

    /// Enqueue (or run) multiple jobs at once, each with its own priority,
    /// and return their IDs. This is the batch counterpart of
    /// [`BackgroundWorker::perform_later_with_priority`]: it replaces a loop
    /// of `perform_later` calls with one round trip to the queue.
    ///
    /// Each entry of `jobs` is one job's arguments paired with its priority
    /// (`None` for the default). Higher values are dequeued first (see
    /// [`Queue::enqueue`]). The returned IDs are in the same order as `jobs`.
    ///
    /// In `BackgroundQueue` mode the whole batch is enqueued atomically by the
    /// built-in providers — either every job is enqueued or none are — and
    /// the IDs are the ones assigned by the queue provider. In
    /// `ForegroundBlocking` mode the jobs run sequentially, in order, and the
    /// first failure returns early without running the rest. In
    /// `BackgroundAsync` mode a task is spawned per job. Priority has no
    /// effect in the two non-queue modes; in both of them fresh IDs are
    /// generated so callers always get stable handles back, matching
    /// `perform_later_with_priority`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::QueueProviderMissing`] when `BackgroundQueue` mode is
    /// selected but no queue provider is populated in the context — no job is
    /// run and no IDs are fabricated. Otherwise returns the provider's batch
    /// enqueue error, or (in `ForegroundBlocking` mode) the first job error.
    async fn perform_all_later_with_priority(
        ctx: &AppContext,
        jobs: Vec<(A, Option<i32>)>,
    ) -> crate::Result<Vec<String>>
    where
        Self: Sized,
    {
        if jobs.is_empty() {
            return Ok(Vec::new());
        }
        let described: Vec<_> = jobs
            .iter()
            .map(|(args, _)| instrumentation::describe_job(&Self::class_name(), args))
            .collect();
        let job_ids = match &ctx.config.workers.mode {
            WorkerMode::BackgroundQueue => {
                if let Some(p) = &ctx.queue_provider {
                    let tags = Self::tags();
                    let tags_option = if tags.is_empty() { None } else { Some(tags) };
                    p.enqueue_batch(Self::class_name(), Self::queue(), jobs, tags_option)
                        .await?
                } else {
                    return Err(Error::QueueProviderMissing);
                }
            }
            WorkerMode::ForegroundBlocking => {
                let worker = Self::build(ctx);
                let run = || async {
                    let mut ids = Vec::with_capacity(jobs.len());
                    for (args, _priority) in jobs {
                        performing(job_name::<Self>(), "inline", worker.perform(args)).await?;
                        ids.push(uuid::Uuid::new_v4().to_string());
                    }
                    Ok::<_, Error>(ids)
                };
                ctx.db_scope_if_unscoped(run).await?
            }
            WorkerMode::BackgroundAsync => {
                // One task per job, matching perform_later's fire-and-forget
                // semantics — handles are dropped, not awaited.
                jobs.into_iter()
                    .map(|(args, _priority)| {
                        let dx = ctx.clone();
                        tokio::spawn(async move {
                            let run = || async {
                                performing(
                                    job_name::<Self>(),
                                    "async",
                                    Self::build(&dx).perform(args),
                                )
                                .await
                            };
                            if let Err(err) = dx.db_scope(run).await {
                                tracing::error!(
                                    err = err.to_string(),
                                    "worker failed to perform job"
                                );
                            }
                        });
                        uuid::Uuid::new_v4().to_string()
                    })
                    .collect()
            }
        };
        described
            .into_iter()
            .for_each(instrumentation::job_enqueued);
        Ok(job_ids)
    }

    async fn perform(&self, args: A) -> crate::Result<()>;
}

/// Initialize the system according to configuration
///
/// # Errors
///
/// This function will return an error if it fails
pub async fn converge(queue: &Queue, config: &QueueConfig) -> Result<()> {
    queue.setup().await?;
    match config {
        #[cfg(feature = "postgres")]
        QueueConfig::Postgres(PostgresQueueConfig {
            dangerously_flush,
            uri: _,
            max_connections: _,
            enable_logging: _,
            connect_timeout: _,
            idle_timeout: _,
            poll_interval_sec: _,
            num_workers: _,
            min_connections: _,
            reaper: _,
            retention: _,
        }) => {
            if *dangerously_flush {
                tracing::warn!("Flush mode enabled - clearing all jobs from queue");
                queue.clear().await?;
            }
        }
        QueueConfig::Redis(RedisQueueConfig {
            dangerously_flush,
            uri: _,
            queues: _,
            num_workers: _,
            reaper: _,
        }) => {
            if *dangerously_flush {
                tracing::warn!("Flush mode enabled - clearing all jobs from queue");
                queue.clear().await?;
            }
        }
        #[cfg(feature = "sqlite")]
        QueueConfig::Sqlite(SqliteQueueConfig {
            dangerously_flush,
            uri: _,
            max_connections: _,
            enable_logging: _,
            connect_timeout: _,
            idle_timeout: _,
            poll_interval_sec: _,
            num_workers: _,
            min_connections: _,
            reaper: _,
            retention: _,
            pragmas: _,
        }) => {
            if *dangerously_flush {
                tracing::warn!("Flush mode enabled - clearing all jobs from queue");
                queue.clear().await?;
            }
        }
    }
    Ok(())
}

/// Create a provider from the `queue` config when `workers.mode` is
/// `BackgroundQueue`; returns `None` in the other worker modes, which need no
/// provider.
///
/// # Errors
///
/// Returns an error if the provider fails to build, if the configured queue
/// kind was not compiled in, or if `workers.mode` is `BackgroundQueue` but the
/// config has no `queue` section. That last case used to yield `Ok(None)`:
/// the app booted, and in a server-only process every `perform_later` then
/// dropped its job while returning a fabricated id. Failing at boot surfaces
/// the misconfiguration before any job is lost.
#[allow(clippy::missing_panics_doc)]
pub async fn create_queue_provider(config: &Config) -> Result<Option<Arc<Queue>>> {
    if config.workers.mode == config::WorkerMode::BackgroundQueue {
        if let Some(queue) = &config.queue {
            match queue {
                #[cfg(feature = "redis")]
                config::QueueConfig::Redis(qcfg) => {
                    tracing::debug!("Creating Redis queue provider");
                    Ok(Some(Arc::new(redis::create_provider(qcfg).await?)))
                }
                #[cfg(feature = "postgres")]
                config::QueueConfig::Postgres(qcfg) => {
                    tracing::debug!("Creating Postgres queue provider");
                    Ok(Some(Arc::new(pg::create_provider(qcfg).await?)))
                }
                #[cfg(feature = "sqlite")]
                config::QueueConfig::Sqlite(qcfg) => {
                    tracing::debug!("Creating SQLite queue provider");
                    Ok(Some(Arc::new(sqlt::create_provider(qcfg).await?)))
                }

                #[allow(unreachable_patterns)]
                _ => Err(Error::string(
                    "No queue provider feature was selected and compiled, but queue configuration \
                     is present",
                )),
            }
        } else {
            Err(Error::string(
                "workers.mode is BackgroundQueue but no `queue` configuration is present; add a \
                 `queue` section with the connection details or change `workers.mode`",
            ))
        }
    } else {
        // tracing::debug!("Worker mode is not BackgroundQueue, skipping queue provider creation");
        Ok(None)
    }
}

#[cfg(test)]
#[cfg(feature = "sqlite")]
mod tests {

    use std::path::Path;

    use insta::assert_debug_snapshot;

    use super::*;
    use crate::tests_cfg;

    fn sqlite_config(db_path: &Path) -> SqliteQueueConfig {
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

    #[tokio::test]
    async fn can_dump_jobs() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = sqlite_config(tree_fs.root.as_path());
        let queue = sqlt::create_provider(&qcfg)
            .await
            .expect("create sqlite queue");

        let pool = sqlx::SqlitePool::connect(&qcfg.uri)
            .await
            .expect("connect to sqlite db");

        queue.setup().await.expect("setup sqlite db");
        tests_cfg::queue::sqlite_seed_data(&pool).await;

        let dump_file = queue
            .dump(
                tree_fs.root.as_path(),
                Some(&vec![JobStatus::Failed, JobStatus::Cancelled]),
                None,
            )
            .await
            .expect("dump jobs");

        assert_debug_snapshot!(std::fs::read_to_string(dump_file).unwrap());
    }

    #[tokio::test]
    async fn cat_import_jobs_form_file() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = sqlite_config(tree_fs.root.as_path());
        let queue = sqlt::create_provider(&qcfg)
            .await
            .expect("create sqlite queue");

        let pool = sqlx::SqlitePool::connect(&qcfg.uri)
            .await
            .expect("connect to sqlite db");

        queue.setup().await.expect("setup sqlite db");

        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlt_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(count, 0);

        queue
            .import(
                PathBuf::from("tests")
                    .join("fixtures")
                    .join("queue")
                    .join("jobs.yaml")
                    .as_path(),
            )
            .await
            .expect("dump import");

        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlt_loco_queue")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(count, 14);
        let jobs = queue.get_jobs(None, None).await.expect("get legacy jobs");
        assert!(jobs.iter().all(|job| job.priority == 0));
    }

    async fn sqlite_queue(db_path: &Path) -> Queue {
        let queue = sqlt::create_provider(&sqlite_config(db_path))
            .await
            .expect("create sqlite queue");
        queue.setup().await.expect("setup sqlite db");
        queue
    }

    #[tokio::test]
    async fn can_dump_and_import_numeric_jobs() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let queue = sqlite_queue(tree_fs.root.as_path()).await;
        let data: serde_json::Value = serde_json::from_str(
            r#"{"integer":18446744073709551615,"nested":[{"amount":12345678901234567890.1234567890123456789}]}"#,
        )
        .expect("parse numeric payload");
        let tags = Some(vec!["archive".to_string()]);
        queue
            .enqueue(
                "NumericJob".to_string(),
                None,
                data.clone(),
                tags.clone(),
                Some(7),
            )
            .await
            .expect("enqueue numeric job");

        let dump_file = queue
            .dump(tree_fs.root.as_path(), None, None)
            .await
            .expect("dump numeric job");
        let original_dump = std::fs::read(&dump_file).expect("read dump");
        queue.clear().await.expect("clear queue");
        queue.import(&dump_file).await.expect("import numeric job");

        let jobs = queue.get_jobs(None, None).await.expect("get imported jobs");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].name, "NumericJob");
        assert_eq!(jobs[0].data, data);
        assert_eq!(jobs[0].priority, 7);
        assert_eq!(jobs[0].tags, tags);
        assert_eq!(
            std::fs::read(&dump_file).expect("read imported dump"),
            original_dump
        );
    }

    #[tokio::test]
    async fn can_enqueue_batch_through_queue() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let queue = sqlite_queue(tree_fs.root.as_path()).await;

        // Empty input is a no-op that touches no provider.
        let none = queue
            .enqueue_batch::<serde_json::Value>("BatchJob".to_string(), None, Vec::new(), None)
            .await
            .expect("empty batch");
        assert!(none.is_empty());

        let ids = queue
            .enqueue_batch(
                "BatchJob".to_string(),
                None,
                vec![
                    (serde_json::json!({"user_id": 1}), None),
                    (serde_json::json!({"user_id": 2}), Some(7)),
                ],
                Some(vec!["batch".to_string()]),
            )
            .await
            .expect("batch enqueue");
        assert_eq!(ids.len(), 2);

        // Each job keeps its own priority; tags apply to the whole batch.
        let jobs = queue.get_jobs(None, None).await.expect("get jobs");
        assert_eq!(jobs.len(), 2);
        for (id, expected_priority) in ids.iter().zip([0, 7]) {
            let job = jobs
                .iter()
                .find(|job| &job.id == id)
                .expect("batched job must be stored");
            assert_eq!(job.name, "BatchJob");
            assert_eq!(job.status, JobStatus::Queued);
            assert_eq!(job.priority, expected_priority);
            assert_eq!(job.tags, Some(vec!["batch".to_string()]));
        }
    }

    #[tokio::test]
    async fn enqueue_batch_without_provider_returns_no_ids() {
        // `Queue::empty` goes through the trait's default `enqueue_batch`,
        // which loops over `enqueue`; the no-op provider reports no ids.
        let ids = Queue::empty()
            .enqueue_batch(
                "BatchJob".to_string(),
                None,
                vec![(serde_json::json!({"user_id": 1}), None)],
                None,
            )
            .await
            .expect("batch enqueue on the no-op provider");
        assert!(ids.is_empty());
    }

    #[tokio::test]
    async fn perform_all_later_runs_jobs_in_order_in_foreground_blocking_mode() {
        static PERFORMED: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

        struct RecordingWorker;
        #[async_trait]
        impl BackgroundWorker<i32> for RecordingWorker {
            fn build(_ctx: &AppContext) -> Self {
                Self
            }
            async fn perform(&self, args: i32) -> Result<()> {
                PERFORMED.lock().expect("lock").push(args);
                Ok(())
            }
        }

        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::ForegroundBlocking;

        let ids = RecordingWorker::perform_all_later_with_priority(
            &ctx,
            vec![(1, None), (2, Some(10)), (3, None)],
        )
        .await
        .expect("perform all later");
        assert_eq!(ids.len(), 3, "one generated id per job");
        assert_eq!(
            *PERFORMED.lock().expect("lock"),
            vec![1, 2, 3],
            "foreground mode runs the jobs in input order"
        );

        let ids = RecordingWorker::perform_all_later(&ctx, Vec::new())
            .await
            .expect("empty perform all later");
        assert!(ids.is_empty());
    }

    #[tokio::test]
    async fn perform_all_later_enqueues_one_batch_in_background_queue_mode() {
        struct TaggedWorker;
        #[async_trait]
        impl BackgroundWorker<serde_json::Value> for TaggedWorker {
            fn tags() -> Vec<String> {
                vec!["batch".to_string()]
            }
            fn build(_ctx: &AppContext) -> Self {
                Self
            }
            async fn perform(&self, _args: serde_json::Value) -> Result<()> {
                Ok(())
            }
        }

        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let queue = Arc::new(sqlite_queue(tree_fs.root.as_path()).await);

        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(queue.clone());

        let ids = TaggedWorker::perform_all_later_with_priority(
            &ctx,
            vec![
                (serde_json::json!({"user_id": 1}), None),
                (serde_json::json!({"user_id": 2}), Some(7)),
            ],
        )
        .await
        .expect("perform all later");
        assert_eq!(ids.len(), 2);

        // The batch lands under the worker's class name and tags, and the ids
        // are the ones the provider assigned, in input order.
        let jobs = queue.get_jobs(None, None).await.expect("get jobs");
        assert_eq!(jobs.len(), 2);
        for (id, expected_priority) in ids.iter().zip([0, 7]) {
            let job = jobs
                .iter()
                .find(|job| &job.id == id)
                .expect("batched job must be stored under the returned id");
            assert_eq!(job.name, "TaggedWorker");
            assert_eq!(job.status, JobStatus::Queued);
            assert_eq!(job.priority, expected_priority);
            assert_eq!(job.tags, Some(vec!["batch".to_string()]));
        }
    }

    #[tokio::test]
    async fn perform_later_without_provider_in_background_queue_mode_is_an_error() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static PERFORMED: AtomicUsize = AtomicUsize::new(0);

        struct CountingWorker;
        #[async_trait]
        impl BackgroundWorker<()> for CountingWorker {
            fn build(_ctx: &AppContext) -> Self {
                Self
            }
            async fn perform(&self, (): ()) -> Result<()> {
                PERFORMED.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }

        // `BackgroundQueue` selected, but nothing to enqueue into. This must
        // surface as an error, not as a fabricated id for a job that is gone.
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = None;

        let err = CountingWorker::perform_later(&ctx, ())
            .await
            .expect_err("perform_later without a provider must fail");
        assert!(matches!(err, Error::QueueProviderMissing), "{err:?}");

        let err = CountingWorker::perform_all_later(&ctx, vec![(), ()])
            .await
            .expect_err("perform_all_later without a provider must fail");
        assert!(matches!(err, Error::QueueProviderMissing), "{err:?}");

        assert_eq!(
            PERFORMED.load(Ordering::SeqCst),
            0,
            "no job may run inline when the queue is missing"
        );
    }

    #[tokio::test]
    async fn create_queue_provider_rejects_background_queue_without_queue_config() {
        let mut config = tests_cfg::config::test_config();
        config.workers.mode = WorkerMode::BackgroundQueue;
        config.queue = None;

        let Err(err) = create_queue_provider(&config).await else {
            panic!("BackgroundQueue without a `queue` section must fail at boot");
        };
        assert!(
            err.to_string().contains("no `queue` configuration"),
            "unexpected error: {err}"
        );

        // The other modes need no provider and must keep returning `None`.
        for mode in [WorkerMode::ForegroundBlocking, WorkerMode::BackgroundAsync] {
            config.workers.mode = mode;
            assert!(create_queue_provider(&config)
                .await
                .expect("non-queue modes need no provider")
                .is_none());
        }
    }

    static FOREGROUND_PERFORMED: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    struct ForegroundDelayedWorker;
    #[async_trait]
    impl BackgroundWorker<()> for ForegroundDelayedWorker {
        fn build(_ctx: &AppContext) -> Self {
            Self
        }
        async fn perform(&self, (): ()) -> Result<()> {
            FOREGROUND_PERFORMED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    static ASYNC_PERFORMED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    struct AsyncDelayedWorker;
    #[async_trait]
    impl BackgroundWorker<()> for AsyncDelayedWorker {
        fn build(_ctx: &AppContext) -> Self {
            Self
        }
        async fn perform(&self, (): ()) -> Result<()> {
            ASYNC_PERFORMED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    struct DelayedWorker;
    #[async_trait]
    impl BackgroundWorker<()> for DelayedWorker {
        fn build(_ctx: &AppContext) -> Self {
            Self
        }
        async fn perform(&self, (): ()) -> Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn perform_in_runs_immediately_in_foreground_blocking_mode() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::ForegroundBlocking;

        ForegroundDelayedWorker::perform_in(&ctx, (), std::time::Duration::from_secs(600))
            .await
            .expect("perform_in");
        assert_eq!(
            FOREGROUND_PERFORMED.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "foreground mode ignores the delay and runs the job synchronously"
        );
    }

    #[tokio::test]
    async fn perform_in_waits_in_background_async_mode() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundAsync;
        // Paused only now: with the clock paused from the start, tokio
        // auto-advances past the SQLite pool's acquire timeout while the
        // context connects (`PoolTimedOut`).
        tokio::time::pause();

        AsyncDelayedWorker::perform_in(&ctx, (), std::time::Duration::from_millis(300))
            .await
            .expect("perform_in");
        // Let the spawned task reach its sleep.
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        tokio::time::advance(std::time::Duration::from_millis(50)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            ASYNC_PERFORMED.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "the job must not run before it is due"
        );
        tokio::time::advance(std::time::Duration::from_millis(400)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            ASYNC_PERFORMED.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "the job runs once it is due"
        );
    }

    #[tokio::test]
    async fn perform_at_without_provider_in_background_queue_mode_is_an_error() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = None;

        let err = DelayedWorker::perform_at(&ctx, (), Utc::now())
            .await
            .expect_err("perform_at without a provider must fail");
        assert!(matches!(err, Error::QueueProviderMissing), "{err:?}");
    }

    /// A provider that relies on every provided method's default.
    struct PlainProvider {
        enqueued: std::sync::atomic::AtomicUsize,
    }

    #[async_trait]
    impl QueueProvider for PlainProvider {
        async fn enqueue(
            &self,
            _class: String,
            _queue: Option<String>,
            _args: JsonValue,
            _tags: Option<Vec<String>>,
            _priority: Option<i32>,
        ) -> Result<Option<String>> {
            self.enqueued
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Some("id".to_string()))
        }
        async fn register_handler(&self, _name: String, _handler: JobHandler) -> Result<()> {
            Ok(())
        }
        async fn run(&self, _tags: Vec<String>) -> Result<()> {
            Ok(())
        }
        async fn setup(&self) -> Result<()> {
            Ok(())
        }
        async fn clear(&self) -> Result<()> {
            Ok(())
        }
        async fn ping(&self) -> Result<()> {
            Ok(())
        }
        async fn get_jobs(
            &self,
            _status: Option<&Vec<JobStatus>>,
            _age_days: Option<i64>,
        ) -> Result<Vec<Job>> {
            Ok(Vec::new())
        }
        async fn cancel_jobs_by_name(&self, _name: &str) -> Result<()> {
            Ok(())
        }
        async fn clear_by_status(&self, _status: Vec<JobStatus>) -> Result<()> {
            Ok(())
        }
        async fn clear_jobs_older_than(
            &self,
            _age_days: i64,
            _status: Option<&Vec<JobStatus>>,
        ) -> Result<()> {
            Ok(())
        }
        async fn requeue(&self, _age_minutes: &i64) -> Result<()> {
            Ok(())
        }
        async fn retry_failed(&self, _id: Option<&str>) -> Result<u64> {
            Ok(0)
        }
        fn describe(&self) -> String {
            "plain provider".to_string()
        }
        fn shutdown(&self) -> Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn default_enqueue_at_rejects_future_jobs() {
        let provider = PlainProvider {
            enqueued: std::sync::atomic::AtomicUsize::new(0),
        };

        let err = provider
            .enqueue_at(
                "Job".to_string(),
                None,
                serde_json::json!({}),
                None,
                None,
                Utc::now() + chrono::Duration::minutes(5),
            )
            .await
            .expect_err("a future job must be rejected by the default impl");
        assert!(
            err.to_string().contains("does not support delayed jobs"),
            "{err}"
        );
        assert_eq!(
            provider.enqueued.load(std::sync::atomic::Ordering::SeqCst),
            0
        );

        // A job that is already due is just an immediate enqueue.
        provider
            .enqueue_at(
                "Job".to_string(),
                None,
                serde_json::json!({}),
                None,
                None,
                Utc::now() - chrono::Duration::seconds(1),
            )
            .await
            .expect("a due job is enqueued immediately");
        assert_eq!(
            provider.enqueued.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }
}
