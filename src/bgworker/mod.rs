use std::{
    fs::OpenOptions,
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
pub(crate) mod execution;
pub(crate) mod in_process;
pub mod inspect;
#[cfg(feature = "postgres")]
pub mod pg;
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
pub(crate) mod process;
#[cfg(feature = "redis")]
pub mod redis;
#[cfg(any(feature = "postgres", feature = "sqlite"))]
pub(crate) mod sql;
#[cfg(feature = "sqlite")]
pub mod sqlt;
#[cfg(loco_db)]
pub(crate) mod transactional;
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
pub(crate) mod unreachable;
#[cfg(all(test, any(feature = "postgres", feature = "sqlite", feature = "redis")))]
mod worker_tests;

use tracing::Instrument as _;

#[cfg(feature = "postgres")]
use crate::config::PostgresQueueConfig;
#[cfg(feature = "sqlite")]
use crate::config::SqliteQueueConfig;
use crate::{
    app::AppContext,
    config::{self, Config, QueueConfig, RedisQueueConfig},
    instrumentation::scrub,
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
    /// panic carried a backtrace (run the worker with `RUST_BACKTRACE=1`
    /// or `logger.pretty_backtrace`).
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

/// Makes panics keep their backtrace (when `RUST_BACKTRACE` or
/// `logger.pretty_backtrace` asks for one), so a job that panics records
/// where. The panic hook already set still runs.
fn keep_panic_backtraces() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let backtrace = crate::backtrace::capture();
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
    /// as its global id); for a job queued by Loco 1.x, its serialized args.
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

/// The error of a job that no retry can help: it fails at the first run,
/// whatever its [`RetryPolicy`].
#[cfg(any(feature = "notifications", feature = "postgres", feature = "sqlite"))]
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub(crate) struct Permanent(pub(crate) String);

#[cfg(any(feature = "postgres", feature = "sqlite"))]
impl Permanent {
    pub(crate) fn is(err: &Error) -> bool {
        matches!(err, Error::Any(err) if err.is::<Self>())
    }
}

/// How a queue provider retries a job's failed runs. Built from
/// [`crate::jobs::Job::max_retries`] and [`crate::jobs::Job::retry_backoff`].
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

/// Why a queued job whose class no registered job has fails. A job queued by
/// an earlier version of the app ends here once its type is gone.
#[doc(hidden)]
pub fn unregistered(name: &str) -> Error {
    Error::Message(format!(
        "no job named `{name}` is registered: list it in `Hooks::jobs`, or give the job that \
         replaced it this `job_name`"
    ))
}

/// Erases a [`crate::jobs::Job`] into a [`JobHandler`]: the handler finds
/// the job's arguments again (loading a record on the app's database) and
/// runs `perform` with `ctx`.
pub(crate) fn erase_job<J: crate::jobs::Job>(ctx: AppContext, scope: JobScope) -> JobHandler {
    handler(J::job_name(), crate::jobs::run_queued::<J>, ctx, scope)
}

/// The [`JobHandler`] of the job `name`, which `perform` runs. It knows no job
/// type, so an app compiles it for none of its jobs.
fn handler(
    name: &'static str,
    perform: crate::jobs::Perform,
    ctx: AppContext,
    scope: JobScope,
) -> JobHandler {
    let ctx = Arc::new(ctx);
    let scope = Arc::new(scope);
    Box::new(move |job_id: JobId, job_data: JobData| {
        let ctx = ctx.clone();
        let scope = scope.clone();
        Box::pin(async move {
            let secrets = crate::jobs::secrets_of(&job_data);
            let request_id = crate::jobs::envelope_request_id(&job_data).map(Arc::from);
            let run = run_guarded(&scope, || {
                crate::controller::scope::with_context(
                    ctx.clone(),
                    performing(
                        name,
                        &job_id,
                        request_id,
                        perform(&ctx, crate::jobs::into_arguments(job_data)),
                    ),
                )
            });
            scrub::with_secrets_of_job(secrets, run).await
        })
            as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), crate::Error>> + Send>>
    })
}

/// `error`, or its text without the values of filtered names when it holds
/// some: what is stored as the job's last error.
fn without_secrets(error: Error) -> Error {
    if let Error::WithBacktrace { inner, backtrace } = error {
        return Error::WithBacktrace {
            inner: Box::new(without_secrets(*inner)),
            backtrace,
        };
    }
    let message = error.to_string();
    let clean = scrub::text(&message);
    if clean == message {
        error
    } else {
        Error::string(&clean)
    }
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
        Ok(result) => result.map_err(without_secrets),
        Err(panic) => {
            let panic_msg = scrub::panic_message(&*panic).unwrap_or("Unknown panic occurred");
            let panic_msg = scrub::text(panic_msg);
            let error = Error::string(&panic_msg);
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

/// Run a job inside its `perform.job` span, with its statements tagged and as
/// work of the request that queued it. The span is always on, as a request's
/// is: what the job logs says which job and which request it is about.
pub(crate) fn performing<F: std::future::Future>(
    name: &'static str,
    id: &str,
    request_id: Option<Arc<str>>,
    job: F,
) -> impl std::future::Future<Output = F::Output> + use<F> {
    let job = in_job_span(name, id, request_id.as_ref(), job);
    execution::queued_by(request_id, job)
}

/// [`performing`], for a job that is run as the work of its request already.
pub(crate) fn in_job_span<F: std::future::Future>(
    name: &'static str,
    id: &str,
    request_id: Option<&Arc<str>>,
    job: F,
) -> impl std::future::Future<Output = F::Output> + use<F> {
    let span = crate::logger::late::job_span(name, id, request_id);
    #[cfg(loco_db)]
    let job =
        crate::instrumentation::sql::tagged(crate::instrumentation::sql::Tagged::Job(name), job);
    job.instrument(span)
}

/// What a queued job runs inside of: the app's clock as the one
/// [`crate::clock::now`] reads, and the app's database as the one loco-orm
/// statements use when none is named (`loco_orm::Current`), once boot has
/// given the queue them ([`Queue::scope_jobs_to`]).
#[derive(Clone, Default)]
pub(crate) struct JobScope {
    clock: Option<crate::clock::Clock>,
    /// Where the jobs that fail are reported.
    errors: Option<crate::error_reporter::ErrorReporter>,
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

/// A job on its way to the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewJob {
    /// The id the job must get, when its enqueuer was already given one.
    pub id: Option<JobId>,
    /// Name of the job.
    pub class: String,
    /// The queue asked for.
    pub queue: Option<String>,
    /// Serialized arguments.
    pub args: JsonValue,
    /// Tags of the job.
    pub tags: Option<Vec<String>>,
    /// Higher runs first; `None` for the default.
    pub priority: Option<i32>,
    /// When the job may start; `None` for now.
    pub run_at: Option<DateTime<Utc>>,
    /// See [`Queue::enqueue_unique`].
    pub unique_key: Option<String>,
}

impl NewJob {
    /// A job with no options.
    #[must_use]
    pub fn new(class: impl Into<String>, args: JsonValue) -> Self {
        Self {
            id: None,
            class: class.into(),
            queue: None,
            args,
            tags: None,
            priority: None,
            run_at: None,
            unique_key: None,
        }
    }

    fn is_due(&self) -> bool {
        self.run_at.is_none_or(|at| at <= Utc::now())
    }

    /// The id given to the job, or a new one.
    #[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
    pub(crate) fn id_or_new(&self) -> JobId {
        self.id.clone().unwrap_or_else(new_job_id)
    }
}

/// An id for a new job, greater than every id this process gave out before. A
/// queue orders jobs of one time by their id, so they run as they were queued.
#[cfg(any(feature = "postgres", feature = "sqlite", feature = "redis"))]
fn new_job_id() -> JobId {
    static IDS: std::sync::Mutex<ulid::Generator> = std::sync::Mutex::new(ulid::Generator::new());

    let id = IDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .generate();
    // An error means that the millisecond has no greater id left.
    id.unwrap_or_else(|_| ulid::Ulid::new()).to_string()
}

/// Queues `job` with the method of `provider` that its options call for.
async fn enqueue_one<P: QueueProvider + ?Sized>(
    provider: &P,
    job: NewJob,
) -> Result<Option<JobId>> {
    let NewJob {
        class,
        queue,
        args,
        tags,
        priority,
        ..
    } = job;
    if let Some(key) = job.unique_key {
        provider
            .enqueue_unique(class, queue, args, tags, priority, key)
            .await
    } else if let Some(run_at) = job.run_at {
        provider
            .enqueue_at(class, queue, args, tags, priority, run_at)
            .await
    } else {
        provider.enqueue(class, queue, args, tags, priority).await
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

    /// Checks a job whose enqueue waits for the commit of the transaction it was
    /// asked for in, and sets [`NewJob::id`] to the id it will have.
    ///
    /// The default sets none: the enqueuer is then told that the id is not
    /// known. A provider that sets ids must keep them in
    /// [`enqueue_deferred`](Self::enqueue_deferred).
    ///
    /// # Errors
    /// Return an error for a job this provider can never queue, so that it is
    /// reported while the transaction can still roll back.
    fn prepare(&self, _job: &mut NewJob) -> Result<()> {
        Ok(())
    }

    /// Queues jobs that waited for a transaction's commit, after
    /// [`prepare`](Self::prepare). They were asked for in one call, so a
    /// provider that can should queue all of them or none.
    ///
    /// The default queues them one at a time.
    ///
    /// # Errors
    /// Returns an error if a job cannot be queued.
    async fn enqueue_deferred(&self, jobs: Vec<NewJob>) -> Result<()> {
        for job in jobs {
            enqueue_one(self, job).await?;
        }
        Ok(())
    }

    /// Told by [`Queue`] once `count` jobs that are due have been queued with
    /// `tags`, so that workers need not wait for their next look at the queue.
    /// Must return at once.
    ///
    /// The default does nothing: the jobs are found by polling.
    fn jobs_added(&self, _count: usize, _tags: Option<&[String]>) {}

    /// Queues `jobs` as part of the open transaction `tx` and answers their
    /// ids in order, or `None` when `tx` is not on the database this queue
    /// is in: they are then queued after the commit.
    ///
    /// # Errors
    /// Returns an error if a job cannot be queued.
    #[cfg(loco_db)]
    async fn enqueue_in(
        &self,
        _tx: &loco_orm::Current,
        _jobs: &[NewJob],
    ) -> Result<Option<Vec<JobId>>> {
        Ok(None)
    }

    /// Registers a pre-erased job handler under `name`.
    ///
    /// # Errors
    /// This function will return an error if it fails to register.
    async fn register_handler(&self, name: String, handler: JobHandler) -> Result<()>;

    /// Sets how failed jobs named `name` are retried. Called by
    /// [`Queue::register_job`] only for jobs with
    /// [`crate::jobs::Job::max_retries`] above zero.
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

    /// Takes where to report a job that fails, before [`run`](Self::run). A
    /// provider that runs jobs reports each failed run there, as unhandled.
    ///
    /// The default drops it: the provider then only stores the failure.
    async fn report_failures_to(&self, _errors: crate::error_reporter::ErrorReporter) {}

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
            errors: Some(ctx.errors.clone()),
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
    /// Inside a `transaction(..)` block the job belongs to the transaction: it
    /// starts only after the commit, and a rollback drops it. A queue in the
    /// transaction's database stores the job in the transaction. Any other is
    /// given the job after the commit; the ID returned is the one the job will
    /// have, or `None` when the provider cannot say yet. If queueing then
    /// fails, the block returns that error although it has committed.
    /// [`Queue::enqueue_batch`], [`Queue::enqueue_at`] and
    /// [`Queue::enqueue_unique`] do the same.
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
        self.submit(NewJob {
            queue,
            tags,
            priority,
            ..NewJob::new(class, serde_json::to_value(args)?)
        })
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
        // Serialize every payload up front; a failure is surfaced before
        // anything is enqueued rather than silently enqueuing a null payload.
        let jobs = jobs
            .into_iter()
            .map(|(args, priority)| Ok((serde_json::to_value(args)?, priority)))
            .collect::<Result<Vec<_>>>()?;
        self.submit_batch(class, queue, jobs, tags).await
    }

    /// [`Queue::enqueue_batch`] of arguments that are serialized already.
    pub(crate) async fn submit_batch(
        &self,
        class: String,
        queue: Option<String>,
        jobs: Vec<(JsonValue, Option<i32>)>,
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
        #[cfg(loco_db)]
        let jobs = if let Some(tx) = transactional::current() {
            let jobs = jobs
                .into_iter()
                .map(|(args, priority)| NewJob {
                    queue: queue.clone(),
                    tags: tags.clone(),
                    priority,
                    ..NewJob::new(class.clone(), args)
                })
                .collect();
            match transactional::submit(&self.0, &tx, jobs).await? {
                Ok(ids) => return Ok(ids.into_iter().flatten().collect()),
                Err(jobs) => jobs
                    .into_iter()
                    .map(|job| (job.args, job.priority))
                    .collect(),
            }
        } else {
            jobs
        };
        let added = tags.clone();
        let ids = self.0.enqueue_batch(class, queue, jobs, tags).await?;
        self.0.jobs_added(ids.len(), added.as_deref());
        Ok(ids)
    }

    /// Queues one job: with the open transaction, after its commit, or now
    /// when none is open.
    pub(crate) async fn submit(&self, job: NewJob) -> Result<Option<JobId>> {
        tracing::debug!(
            worker = job.class,
            queue = ?job.queue,
            tags = ?job.tags,
            run_at = ?job.run_at,
            key = job.unique_key,
            "Enqueuing background job"
        );
        #[cfg(loco_db)]
        let job = if let Some(tx) = transactional::current() {
            match transactional::submit(&self.0, &tx, vec![job]).await? {
                Ok(ids) => return Ok(ids.into_iter().flatten().next()),
                Err(mut jobs) => match jobs.pop() {
                    Some(job) => job,
                    None => return Ok(None),
                },
            }
        } else {
            job
        };
        let due = usize::from(job.is_due());
        let tags = job.tags.clone();
        let id = enqueue_one(&*self.0, job).await?;
        self.0.jobs_added(due, tags.as_deref());
        Ok(id)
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
        self.submit(NewJob {
            queue,
            tags,
            priority,
            run_at: Some(run_at),
            ..NewJob::new(class, serde_json::to_value(args)?)
        })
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
        self.submit(NewJob {
            queue,
            tags,
            priority,
            unique_key: Some(key),
            ..NewJob::new(class, serde_json::to_value(args)?)
        })
        .await
    }

    /// Runs the worker loop for this [`Queue`].
    ///
    /// # Errors
    ///
    /// This function will return an error if fails
    pub async fn run(&self, tags: Vec<String>) -> Result<()> {
        tracing::info!("Starting background job processing");
        if let Some(errors) = self.job_scope().errors {
            self.0.report_failures_to(errors).await;
        }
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
        self.connect_job::<J>(ctx).await
    }

    /// [`Queue::register_job`], built here and not in the app that calls it.
    pub(crate) fn connect_job<'a, J: crate::jobs::Job>(
        &'a self,
        ctx: &AppContext,
    ) -> futures_util::future::BoxFuture<'a, Result<()>> {
        let policy = (J::max_retries() > 0).then(|| RetryPolicy {
            max_retries: J::max_retries(),
            backoff: J::retry_backoff(),
        });
        let handler = erase_job::<J>(ctx.clone(), self.job_scope());
        self.connect(J::job_name(), handler, policy)
    }

    fn connect(
        &self,
        name: &'static str,
        handler: JobHandler,
        policy: Option<RetryPolicy>,
    ) -> futures_util::future::BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.register_job_handler(name, handler).await?;
            if let Some(policy) = policy {
                self.0.set_retry_policy(name.to_string(), policy).await?;
            }
            Ok(())
        })
    }

    /// Registers `J` with a retry policy read at boot (from config, say)
    /// instead of [`crate::jobs::Job::max_retries`].
    ///
    /// Best effort: on a provider without retries this logs a warning and
    /// the jobs run once, where [`Queue::register_job`] fails boot.
    ///
    /// # Errors
    ///
    /// When the provider refuses the handler.
    pub async fn register_job_with_retry_policy<J: crate::jobs::Job>(
        &self,
        ctx: &AppContext,
        policy: RetryPolicy,
    ) -> Result<()> {
        let name = J::job_name();
        let handler = erase_job::<J>(ctx.clone(), self.job_scope());
        self.register_job_handler(name, handler).await?;
        if policy.max_retries > 0
            && let Err(err) = self.0.set_retry_policy(name.to_string(), policy).await
        {
            tracing::warn!(
                job = name,
                err = err.to_string(),
                "queue provider does not retry; jobs run once"
            );
        }
        Ok(())
    }

    async fn register_job_handler(&self, name: &'static str, handler: JobHandler) -> Result<()> {
        tracing::info!(job = name, "Registering job");
        self.0.register_handler(name.to_string(), handler).await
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
    /// The file has the arguments of the jobs as they are, so only its owner can read it.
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
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&dump_file)?;
        // One of the same second is written over, and keeps the mode it has.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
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
        let import_bytes = tokio::fs::read(path).await.map_err(|err| {
            std::io::Error::new(
                err.kind(),
                format!("cannot read `{}`: {err}", path.display()),
            )
        })?;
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
            process: _,
            retention: _,
            enable_listen_notify: _,
            session_pooler: _,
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
            process: _,
            retention: _,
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
            process: _,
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
///
/// In a console session that may not write, the provider refuses what changes the queue.
#[allow(clippy::missing_panics_doc)]
pub async fn create_queue_provider(config: &Config) -> Result<Option<Arc<Queue>>> {
    let queue = build_queue_provider(config).await?;
    #[cfg(all(feature = "console", loco_db))]
    if let Some(held) = crate::console::held() {
        return Ok(queue.map(|queue| held.queue(queue)));
    }
    Ok(queue)
}

async fn build_queue_provider(config: &Config) -> Result<Option<Arc<Queue>>> {
    if config.workers.mode == config::WorkerMode::BackgroundQueue {
        if let Some(queue) = &config.queue {
            #[cfg(any(feature = "redis", feature = "postgres", feature = "sqlite"))]
            let shutdown_timeout = std::time::Duration::from_millis(config.shutdown_timeout);
            match queue {
                #[cfg(feature = "redis")]
                config::QueueConfig::Redis(qcfg) => {
                    tracing::debug!("Creating Redis queue provider");
                    Ok(Some(Arc::new(
                        redis::create_provider(qcfg, shutdown_timeout).await?,
                    )))
                }
                #[cfg(feature = "postgres")]
                config::QueueConfig::Postgres(qcfg) => {
                    tracing::debug!("Creating Postgres queue provider");
                    Ok(Some(Arc::new(
                        pg::create_provider(qcfg, shutdown_timeout).await?,
                    )))
                }
                #[cfg(feature = "sqlite")]
                config::QueueConfig::Sqlite(qcfg) => {
                    tracing::debug!("Creating SQLite queue provider");
                    Ok(Some(Arc::new(
                        sqlt::create_provider(qcfg, shutdown_timeout).await?,
                    )))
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
    use crate::config::WorkerMode;
    use crate::jobs::{Job as _, Json};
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
            process: crate::config::WorkerProcessConfig::default(),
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
        let queue = sqlt::create_provider(&qcfg, std::time::Duration::from_secs(5))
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

        // It has the arguments in clear.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dump_file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_debug_snapshot!(std::fs::read_to_string(dump_file).unwrap());
    }

    #[tokio::test]
    async fn cat_import_jobs_form_file() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp folder");
        let qcfg = sqlite_config(tree_fs.root.as_path());
        let queue = sqlt::create_provider(&qcfg, std::time::Duration::from_secs(5))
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
                PathBuf::from("../tests")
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
        let queue =
            sqlt::create_provider(&sqlite_config(db_path), std::time::Duration::from_secs(5))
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

        struct RecordingJob;
        impl crate::jobs::Job for RecordingJob {
            type Args = Json<i32>;
            async fn perform(_ctx: &crate::app::AppContext, Json(args): Json<i32>) -> Result<()> {
                PERFORMED.lock().expect("lock").push(args);
                Ok(())
            }
        }

        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::ForegroundBlocking;

        let ids = RecordingJob::set()
            .priority_by(|Json(n)| if *n == 2 { 10 } else { 0 })
            .perform_all_later(&ctx, &[Json(1), Json(2), Json(3)])
            .await
            .expect("perform all later");
        assert_eq!(ids.len(), 3, "one generated id per job");
        assert_eq!(
            *PERFORMED.lock().expect("lock"),
            vec![1, 2, 3],
            "foreground mode runs the jobs in input order"
        );

        let ids = RecordingJob::perform_all_later(&ctx, &[])
            .await
            .expect("empty perform all later");
        assert!(ids.is_empty());
    }

    #[tokio::test]
    async fn perform_all_later_enqueues_one_batch_in_background_queue_mode() {
        struct TaggedJob;
        impl crate::jobs::Job for TaggedJob {
            type Args = Json<serde_json::Value>;
            fn tags() -> &'static [&'static str] {
                &["batch"]
            }
            async fn perform(
                _ctx: &crate::app::AppContext,
                Json(_args): Json<serde_json::Value>,
            ) -> Result<()> {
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

        let ids = TaggedJob::set()
            .priority_by(|Json(args)| if args["user_id"] == 2 { 7 } else { 0 })
            .perform_all_later(
                &ctx,
                &[
                    Json(serde_json::json!({"user_id": 1})),
                    Json(serde_json::json!({"user_id": 2})),
                ],
            )
            .await
            .expect("perform all later");
        assert_eq!(ids.len(), 2);

        // The batch lands under the job's name and tags, and the ids
        // are the ones the provider assigned, in input order.
        let jobs = queue.get_jobs(None, None).await.expect("get jobs");
        assert_eq!(jobs.len(), 2);
        for (id, expected_priority) in ids.iter().zip([0, 7]) {
            let job = jobs
                .iter()
                .find(|job| &job.id == id)
                .expect("batched job must be stored under the returned id");
            assert_eq!(job.name, "TaggedJob");
            assert_eq!(job.status, JobStatus::Queued);
            assert_eq!(job.priority, expected_priority);
            assert_eq!(job.tags, Some(vec!["batch".to_string()]));
        }
    }

    #[tokio::test]
    async fn perform_later_without_provider_in_background_queue_mode_is_an_error() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static PERFORMED: AtomicUsize = AtomicUsize::new(0);

        struct CountingJob;
        impl crate::jobs::Job for CountingJob {
            type Args = Json<()>;
            async fn perform(_ctx: &crate::app::AppContext, Json(()): Json<()>) -> Result<()> {
                PERFORMED.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }

        // `BackgroundQueue` selected, but nothing to enqueue into. This must
        // surface as an error, not as a fabricated id for a job that is gone.
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = None;

        let err = CountingJob::perform_later(&ctx, &Json(()))
            .await
            .expect_err("perform_later without a provider must fail");
        assert!(matches!(err, Error::QueueProviderMissing), "{err:?}");

        let err = CountingJob::perform_all_later(&ctx, &[Json(()), Json(())])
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

    struct ForegroundDelayedJob;
    impl crate::jobs::Job for ForegroundDelayedJob {
        type Args = Json<()>;
        async fn perform(_ctx: &crate::app::AppContext, Json(()): Json<()>) -> Result<()> {
            FOREGROUND_PERFORMED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    static ASYNC_PERFORMED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    struct AsyncDelayedJob;
    impl crate::jobs::Job for AsyncDelayedJob {
        type Args = Json<()>;
        async fn perform(_ctx: &crate::app::AppContext, Json(()): Json<()>) -> Result<()> {
            ASYNC_PERFORMED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    struct DelayedJob;
    impl crate::jobs::Job for DelayedJob {
        type Args = Json<()>;
        async fn perform(_ctx: &crate::app::AppContext, Json(()): Json<()>) -> Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_delayed_job_runs_immediately_in_foreground_blocking_mode() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::ForegroundBlocking;

        ForegroundDelayedJob::set()
            .wait(std::time::Duration::from_secs(600))
            .perform_later(&ctx, &Json(()))
            .await
            .expect("a delayed job");
        assert_eq!(
            FOREGROUND_PERFORMED.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "foreground mode ignores the delay and runs the job synchronously"
        );
    }

    #[tokio::test]
    async fn a_delayed_job_waits_in_background_async_mode() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundAsync;
        // Paused only now: with the clock paused from the start, tokio
        // auto-advances past the SQLite pool's acquire timeout while the
        // context connects (`PoolTimedOut`).
        tokio::time::pause();

        AsyncDelayedJob::set()
            .wait(std::time::Duration::from_millis(300))
            .perform_later(&ctx, &Json(()))
            .await
            .expect("a delayed job");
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
    async fn a_delayed_job_without_provider_in_background_queue_mode_is_an_error() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = None;

        let err = DelayedJob::set()
            .wait_until(Utc::now())
            .perform_later(&ctx, &Json(()))
            .await
            .expect_err("a delayed job without a provider must fail");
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
