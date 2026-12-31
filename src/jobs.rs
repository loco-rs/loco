//! Background jobs, as Rails' Active Job.
//!
//! A job is a plain struct with a [`Job`] impl, listed once in
//! `Hooks::jobs`. Its argument is a typed value; a record is queued as its id
//! and found again when the job runs (Rails' Global ID), so the job sees the
//! row as it is then, not as it was when queued.
//!
//! ```rust,ignore (needs an app)
//! pub struct NotifyCommentersJob;
//!
//! impl Job for NotifyCommentersJob {
//!     type Args = Post;
//!     async fn perform(ctx: &AppContext, post: Post) -> Result<()> {
//!         for user in post.commenters().await? {
//!             PostMailer::updated(&post, &user).deliver_later(ctx).await?;
//!         }
//!         Ok(())
//!     }
//! }
//!
//! // in a handler:
//! NotifyCommentersJob::perform_later(&ctx, &post).await?;
//! ```
//!
//! [`Job::set`] changes one enqueue: when it runs, on which queue, how
//! urgently, or at most once per key (Rails' `set`):
//!
//! ```rust,ignore (needs an app)
//! NotifyCommentersJob::set()
//!     .wait(Duration::from_secs(600))
//!     .perform_later(&ctx, &post)
//!     .await?;
//! ```
//!
//! `perform_later` hands the job to `ctx.queue_provider`; a test
//! environment runs it inline or keeps it in an in-memory queue for
//! assertions. `perform` runs with the app's database in scope.

use std::{any::type_name, borrow::Cow, future::Future, pin::Pin, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

use crate::{
    app::AppContext,
    bgworker::{
        execution::{self, Execution},
        in_job_span, in_process, performing, NewJob, Queue,
    },
    config::WorkerMode,
    instrumentation::{self, scrub},
    spawn::Scopes,
    Error, Result,
};

/// The queue a job goes to when [`Job::queue`] names none.
pub const DEFAULT_QUEUE: &str = "default";

const JOB_CLASS: &str = "job_class";
const QUEUE_NAME: &str = "queue_name";
const ARGUMENTS: &str = "arguments";
/// The request the job was queued by, when one was being served.
const REQUEST_ID: &str = "request_id";
#[cfg(loco_db)]
const GLOBAL_ID: &str = "_aj_globalid";

/// A value a job can take as its argument.
///
/// It is turned into JSON when queued and back when the job runs. A record
/// is queued as its primary key and loaded again on the way back; a missing
/// row then fails the job with the error of `find`, `Couldn't find Post with
/// 'id'=1` (Rails' `ActiveJob::DeserializationError`).
///
/// Every model implements it. A plain value goes in [`Json`]; any other
/// argument type implements it by hand.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a job's argument",
    label = "this type does not implement `JobArgs`",
    note = "a plain value goes in `Json`: `type Args = Json<{Self}>`, where the value is `Serialize + DeserializeOwned + Send + Sync + 'static`"
)]
pub trait JobArgs: Sized + Send + Sync + 'static {
    /// The queued form of the argument.
    ///
    /// # Errors
    ///
    /// When the value cannot be represented as JSON.
    fn serialize_args(&self) -> Result<Value>;

    /// The argument again, from its queued form. A record is found again
    /// here, on the database in scope.
    ///
    /// # Errors
    ///
    /// When the queued form does not decode, or a record no longer exists.
    fn deserialize_args(value: Value) -> impl Future<Output = Result<Self>> + Send;
}

/// A record is queued as its global id, `{"_aj_globalid":
/// "gid://<app>/<Model>/<key>"}`, and found again by key before the job
/// runs.
#[cfg(loco_db)]
impl<M> JobArgs for M
where
    M: loco_orm::Keyed,
    M::Key: Serialize + DeserializeOwned,
{
    fn serialize_args(&self) -> Result<Value> {
        let key = match serde_json::to_value(self.key())? {
            Value::String(text) => text,
            other => other.to_string(),
        };
        Ok(serde_json::json!({ GLOBAL_ID: format!("gid://{}/{}/{key}", app_name::<M>(), M::NAME) }))
    }

    async fn deserialize_args(value: Value) -> Result<Self> {
        let key = global_id_key::<M>(&value)?;
        Ok(M::find(key).await?)
    }
}

/// The app a global id names: the crate the model is defined in.
#[cfg(loco_db)]
fn app_name<M>() -> &'static str {
    let full = type_name::<M>();
    full.split("::").next().unwrap_or(full)
}

/// The key of `M`'s global id in `value`.
#[cfg(loco_db)]
fn global_id_key<M>(value: &Value) -> Result<M::Key>
where
    M: loco_orm::Keyed,
    M::Key: DeserializeOwned,
{
    let bad = || Error::Message(format!("not a global id of {}: {value}", M::NAME));
    let gid = value
        .get(GLOBAL_ID)
        .and_then(Value::as_str)
        .ok_or_else(bad)?;
    let path = gid.strip_prefix("gid://").ok_or_else(bad)?;
    let (_app, rest) = path.split_once('/').ok_or_else(bad)?;
    let (model, key) = rest.split_once('/').ok_or_else(bad)?;
    if model != M::NAME {
        return Err(bad());
    }
    serde_json::from_str::<M::Key>(key)
        .or_else(|_| serde_json::from_value::<M::Key>(Value::String(key.to_string())))
        .map_err(|_| bad())
}

/// A plain argument goes in the same `Json` a handler uses, and is queued as
/// its JSON: a count, a string, a struct of ids.
///
/// ```rust,ignore (needs an app)
/// impl Job for ResizeJob {
///     type Args = Json<ResizeArgs>;
///     async fn perform(ctx: &AppContext, Json(args): Json<ResizeArgs>) -> Result<()> { .. }
/// }
/// ResizeJob::perform_later(&ctx, &Json(args)).await?;
/// ```
pub use crate::controller::Json;

impl<T> JobArgs for Json<T>
where
    T: Serialize + DeserializeOwned + Send + Sync + 'static,
{
    fn serialize_args(&self) -> Result<Value> {
        Ok(serde_json::to_value(&self.0)?)
    }

    async fn deserialize_args(value: Value) -> Result<Self> {
        Ok(Self(serde_json::from_value(value)?))
    }
}

/// A unit of work run outside the request, as Rails' `ApplicationJob`.
///
/// Implement [`Job::perform`]; call [`Job::perform_later`] to queue it or
/// [`Job::perform_now`] to run it in place. Register the type in
/// `Hooks::jobs` so a worker process can run it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a `Job`",
    label = "this type must implement `Job`",
    note = "generate one with `cargo loco generate job <name>`"
)]
pub trait Job: Sized + Send + Sync + 'static {
    /// What the job receives. A model record is queued as its id.
    type Args: JobArgs;

    /// The queue the job goes to; `None` is the default queue (Rails'
    /// `queue_as`).
    #[must_use]
    fn queue() -> Option<&'static str> {
        None
    }

    /// The tags the job is queued with. A worker process started with
    /// `--worker=<tags>` runs only the jobs that carry one of them.
    #[must_use]
    fn tags() -> &'static [&'static str] {
        &[]
    }

    /// How many times a failed run is retried before the job is marked
    /// failed (Rails' `retry_on attempts:`). `0` makes the first failure
    /// final. Only the Postgres and `SQLite` queues retry; registering a job
    /// with retries on another one is an error.
    #[must_use]
    fn max_retries() -> u32 {
        0
    }

    /// Delay before the first retry; each later retry waits twice as long,
    /// up to an hour (Rails' `retry_on wait:`).
    #[must_use]
    fn retry_backoff() -> Duration {
        Duration::from_secs(5)
    }

    /// The name the job is queued under: the type's name without its module
    /// path (`NotifyCommentersJob`). Return the old name here after renaming
    /// a job, so those already queued still run.
    #[must_use]
    fn job_name() -> &'static str {
        let full = type_name::<Self>();
        full.rfind(':').map_or(full, |at| &full[at + 1..])
    }

    /// Does the work. Runs in a worker (or inline in tests) with the app's
    /// database in scope.
    ///
    /// # Errors
    ///
    /// Any error fails this run; the queue retries it up to
    /// [`Job::max_retries`] times.
    fn perform(ctx: &AppContext, args: Self::Args) -> impl Future<Output = Result<()>> + Send;

    /// Options for the next `perform_later` or `perform_all_later` (Rails'
    /// `set`): `DigestJob::set().queue("low").priority(5)`.
    fn set() -> ConfiguredJob<Self> {
        ConfiguredJob::default()
    }

    /// Queues the job with `args` and returns its id once it is enqueued
    /// (Rails' `perform_later`). A record is queued as its id.
    ///
    /// What happens follows `workers.mode`: `BackgroundQueue` stores the job
    /// on `ctx.queue_provider` for a worker; `ForegroundBlocking` runs it
    /// here, before returning (Rails' inline adapter); `BackgroundAsync`
    /// runs it on a task of this process. Either way the arguments make the
    /// round trip, so `perform` sees a record as the database has it then.
    ///
    /// # Errors
    ///
    /// When the arguments do not serialize, the queue refuses the job or is
    /// not configured ([`Error::QueueProviderMissing`]), or, inline, what the
    /// job returns.
    fn perform_later(
        ctx: &AppContext,
        args: &Self::Args,
    ) -> impl Future<Output = Result<String>> + Send {
        Self::set().perform_later(ctx, args)
    }

    /// Queues one job per entry of `args` in one round trip to the queue and
    /// returns their ids in the same order (Rails' `perform_all_later`).
    ///
    /// The built-in queues store all of them or none. Run inline, the jobs
    /// run in order and the first failure stops the rest.
    ///
    /// # Errors
    ///
    /// Same as [`Job::perform_later`].
    fn perform_all_later(
        ctx: &AppContext,
        args: &[Self::Args],
    ) -> impl Future<Output = Result<Vec<String>>> + Send {
        Self::set().perform_all_later(ctx, args)
    }

    /// Runs the job in place, without the queue (Rails' `perform_now`).
    ///
    /// # Errors
    ///
    /// Whatever [`Job::perform`] returns.
    fn perform_now(ctx: &AppContext, args: Self::Args) -> impl Future<Output = Result<()>> + Send {
        Self::perform(ctx, args)
    }
}

#[derive(Clone, Copy, Default)]
enum When {
    #[default]
    Now,
    In(Duration),
    At(DateTime<Utc>),
}

type PriorityOf<A> = Box<dyn Fn(&A) -> i32 + Send + Sync>;

/// A job with options for one enqueue, from [`Job::set`] (Rails'
/// `ActiveJob::ConfiguredJob`).
#[must_use = "options do nothing until `perform_later` or `perform_all_later` is called"]
pub struct ConfiguredJob<J: Job> {
    when: When,
    queue: Option<String>,
    priority: Option<PriorityOf<J::Args>>,
    unique: Option<String>,
}

impl<J: Job> Default for ConfiguredJob<J> {
    fn default() -> Self {
        Self {
            when: When::Now,
            queue: None,
            priority: None,
            unique: None,
        }
    }
}

impl<J: Job> std::fmt::Debug for ConfiguredJob<J> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfiguredJob")
            .field("job", &J::job_name())
            .field("queue", &self.queue_name())
            .field("unique", &self.unique)
            .finish_non_exhaustive()
    }
}

impl<J: Job> ConfiguredJob<J> {
    /// Runs the job once `delay` has passed (Rails' `wait:`).
    ///
    /// The Postgres and `SQLite` queues store the delay. `BackgroundAsync`
    /// sleeps in this process and loses the job on restart;
    /// `ForegroundBlocking` runs it at once, so a test sees its effect.
    pub const fn wait(mut self, delay: Duration) -> Self {
        self.when = When::In(delay);
        self
    }

    /// Runs the job at `time`; a time in the past means now (Rails'
    /// `wait_until:`). See [`ConfiguredJob::wait`].
    pub const fn wait_until(mut self, time: DateTime<Utc>) -> Self {
        self.when = When::At(time);
        self
    }

    /// Sends the job to `queue` instead of [`Job::queue`] (Rails' `queue:`).
    pub fn queue(mut self, queue: impl Into<String>) -> Self {
        self.queue = Some(queue.into());
        self
    }

    /// Runs the job before those with a lower priority (Rails' `priority:`,
    /// though there a lower number goes first). The default is 0.
    pub fn priority(self, priority: i32) -> Self {
        self.priority_by(move |_| priority)
    }

    /// The priority as a function of the arguments, so each job of a
    /// `perform_all_later` can have its own.
    pub fn priority_by(
        mut self,
        priority: impl Fn(&J::Args) -> i32 + Send + Sync + 'static,
    ) -> Self {
        self.priority = Some(Box::new(priority));
        self
    }

    /// Queues the job unless one with the same `key` is still waiting; then
    /// `perform_later` returns that job's id. A job a worker has picked up no
    /// longer counts, so an event that arrives while it runs gets a run after
    /// it.
    ///
    /// Needs the Postgres or `SQLite` queue. The other worker modes queue
    /// nothing, so there the job always runs.
    pub fn unique(mut self, key: impl Into<String>) -> Self {
        self.unique = Some(key.into());
        self
    }

    /// Queues the job with these options. See [`Job::perform_later`].
    ///
    /// # Errors
    ///
    /// Same as [`Job::perform_later`], and when the queue does not support an
    /// option or `unique` is combined with a delay.
    pub fn perform_later(
        self,
        ctx: &AppContext,
        args: &J::Args,
    ) -> impl Future<Output = Result<String>> + Send {
        let job = self.serialize(args);
        self.order().perform_later(ctx, job)
    }

    /// Queues one job per entry of `args` with these options. See
    /// [`Job::perform_all_later`].
    ///
    /// Delayed jobs are queued one by one, so an error can leave the first
    /// ones queued.
    ///
    /// # Errors
    ///
    /// Same as [`Job::perform_later`], and when `unique` is set: one key
    /// cannot name several jobs.
    pub fn perform_all_later(
        self,
        ctx: &AppContext,
        args: &[J::Args],
    ) -> impl Future<Output = Result<Vec<String>>> + Send {
        let jobs = args
            .iter()
            .map(|args| self.serialize(args))
            .collect::<Result<Vec<_>>>();
        self.order().perform_all_later(ctx, jobs)
    }

    fn queue_name(&self) -> Cow<'static, str> {
        let queue = self.queue.clone().map(Cow::Owned);
        queue.unwrap_or_else(|| Cow::Borrowed(J::queue().unwrap_or(DEFAULT_QUEUE)))
    }

    fn order(self) -> Order {
        Order {
            queue: self.queue_name(),
            when: self.when,
            unique: self.unique,
            name: J::job_name(),
            type_name: type_name::<J>(),
            tags: J::tags(),
            perform: run_queued::<J>,
        }
    }

    fn serialize(&self, args: &J::Args) -> Result<Serialized> {
        Ok(Serialized {
            arguments: args.serialize_args()?,
            request_id: execution::request_id(),
            priority: self.priority.as_ref().map(|of| of(args)),
        })
    }
}

/// A job that is about to be queued.
struct Serialized {
    arguments: Value,
    /// The request that queues it, or whose job does.
    request_id: Option<Arc<str>>,
    priority: Option<i32>,
}

impl Serialized {
    /// What the queue stores for the job.
    fn data(&mut self, name: &str, queue: &str) -> Value {
        envelope(
            name,
            queue,
            self.arguments.take(),
            self.request_id.as_deref(),
        )
    }

    /// The job in the log line of the request that queues it.
    fn describe(&self, name: &'static str) -> Option<Cow<'static, str>> {
        instrumentation::describe_job(name, &self.arguments)
    }
}

/// Runs a job on its serialized arguments: [`run_queued`].
pub(crate) type Perform = for<'a> fn(&'a AppContext, Value) -> Boxed<'a, ()>;

/// A [`ConfiguredJob`] whose job is known by its values, not by its type: how
/// jobs are queued is compiled here, once, and not in the app for each job.
struct Order {
    queue: Cow<'static, str>,
    when: When,
    unique: Option<String>,
    name: &'static str,
    type_name: &'static str,
    tags: &'static [&'static str],
    perform: Perform,
}

impl Order {
    fn perform_later(self, ctx: &AppContext, job: Result<Serialized>) -> Boxed<'_, String> {
        Box::pin(async move {
            check_listed(ctx, self.name, self.type_name)?;
            let job = job?;
            let run_at = self.run_at(ctx)?;
            if self.unique.is_some() && run_at.is_some() {
                return Err(Error::string(
                    "a unique job cannot be delayed: use `unique` without `wait` or `wait_until`",
                ));
            }
            self.dispatch(ctx, job, run_at).await
        })
    }

    fn perform_all_later(
        self,
        ctx: &AppContext,
        jobs: Result<Vec<Serialized>>,
    ) -> Boxed<'_, Vec<String>> {
        Box::pin(async move {
            check_listed(ctx, self.name, self.type_name)?;
            let jobs = jobs?;
            if self.unique.is_some() {
                return Err(Error::string(
                    "`unique` names one job: call `perform_later` for each instead of `perform_all_later`",
                ));
            }
            if jobs.is_empty() {
                return Ok(Vec::new());
            }
            let run_at = self.run_at(ctx)?;
            if run_at.is_none() && ctx.config.workers.mode == WorkerMode::BackgroundQueue {
                #[allow(clippy::needless_collect)] // `jobs` moves into the batch
                let described: Vec<_> = jobs.iter().map(|job| job.describe(self.name)).collect();
                let jobs = jobs
                    .into_iter()
                    .map(|mut job| (job.data(self.name, &self.queue), job.priority))
                    .collect();
                let ids = provider(ctx)?
                    .submit_batch(
                        self.name.to_string(),
                        Some(self.queue.to_string()),
                        jobs,
                        self.tags(),
                    )
                    .await?;
                described
                    .into_iter()
                    .for_each(instrumentation::job_enqueued);
                return Ok(ids);
            }
            let mut ids = Vec::with_capacity(jobs.len());
            for job in jobs {
                ids.push(self.dispatch(ctx, job, run_at).await?);
            }
            Ok(ids)
        })
    }

    fn run_at(&self, ctx: &AppContext) -> Result<Option<DateTime<Utc>>> {
        match self.when {
            When::Now => Ok(None),
            When::At(time) => Ok(Some(time)),
            When::In(delay) => chrono::Duration::from_std(delay)
                .ok()
                .and_then(|delay| ctx.clock.now().checked_add_signed(delay))
                .map(Some)
                .ok_or_else(|| Error::string("`wait`: the delay is out of range")),
        }
    }

    fn tags(&self) -> Option<Vec<String>> {
        (!self.tags.is_empty()).then(|| self.tags.iter().map(ToString::to_string).collect())
    }

    /// Queues or runs one job, as `workers.mode` says.
    async fn dispatch(
        &self,
        ctx: &AppContext,
        mut job: Serialized,
        run_at: Option<DateTime<Utc>>,
    ) -> Result<String> {
        let (name, perform) = (self.name, self.perform);
        let described = job.describe(name);
        // The id of a job no queue gives one.
        let own_id = uuid::Uuid::new_v4;
        match &ctx.config.workers.mode {
            WorkerMode::BackgroundQueue => {
                let job = NewJob {
                    queue: Some(self.queue.to_string()),
                    tags: self.tags(),
                    priority: job.priority,
                    run_at,
                    unique_key: self.unique.clone(),
                    ..NewJob::new(name, job.data(name, &self.queue))
                };
                // Boxed, like `run_inline`: whoever queues a job would otherwise hold the
                // queue's futures on its stack.
                let id = Box::pin(provider(ctx)?.submit(job)).await?;
                instrumentation::job_enqueued(described);
                Ok(id.unwrap_or_else(|| own_id().to_string()))
            }
            WorkerMode::ForegroundBlocking => {
                instrumentation::job_enqueued(described);
                let id = own_id().to_string();
                run_inline(
                    ctx,
                    name,
                    &id,
                    job.request_id,
                    scrub::secrets(&job.arguments),
                    perform(ctx, job.arguments),
                )
                .await?;
                Ok(id)
            }
            WorkerMode::BackgroundAsync => {
                instrumentation::job_enqueued(described);
                let ctx = ctx.clone();
                let id = own_id();
                spawn_after_commit(move || {
                    let unfinished = in_process::add(name, run_at.is_none());
                    let slot = run_at.is_none().then(|| line_up(&ctx));
                    let scopes = Scopes::here();
                    run_in_process(
                        ctx, scopes, name, perform, id, job, run_at, unfinished, slot,
                    )
                })?;
                Ok(id.to_string())
            }
        }
    }
}

type Boxed<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// The place of a job that is due among those this process runs at once.
fn line_up(ctx: &AppContext) -> in_process::Slot {
    ctx.job_slots().line_up(|| ctx.config.workers.job_limit())
}

/// Runs a job on a task of this process, once `run_at` has come and it is the
/// job's turn. Every job that waits holds one of these. A job that is due has
/// its `slot` from the moment it was queued; a delayed one lines up when its
/// time has come.
#[allow(clippy::too_many_arguments)]
async fn run_in_process(
    ctx: AppContext,
    scopes: Scopes,
    name: &'static str,
    perform: Perform,
    id: uuid::Uuid,
    job: Serialized,
    run_at: Option<DateTime<Utc>>,
    unfinished: in_process::Unfinished,
    slot: Option<in_process::Slot>,
) {
    if let Some(run_at) = run_at {
        if let Ok(wait) = (run_at - ctx.clock.now()).to_std() {
            tokio::time::sleep(wait).await;
        }
        unfinished.start();
    }
    let _slot = slot.unwrap_or_else(|| line_up(&ctx)).turn().await;
    // Before the scopes, which would be entered once more for it.
    in_process::let_others_run().await;
    let mut buffer = uuid::Uuid::encode_buffer();
    let id: &str = id.hyphenated().encode_lower(&mut buffer);
    let execution = Execution {
        name,
        id,
        attempt: 1,
        request_id: job.request_id.as_deref(),
    };
    let secrets = scrub::secrets(&job.arguments);
    let run = perform(&ctx, job.arguments);
    let run = in_job_span(name, id, job.request_id.as_ref(), run);
    let run = in_process::run(execution, &ctx.errors, run);
    let run = scrub::with_secrets_of_job(secrets, run);
    // Around all of it: an error sink may start work of its own.
    let run = execution::queued_by(job.request_id.clone(), run);
    scopes.of_job(&ctx).run(run).await;
}

/// Runs a job where it was queued, in a scope of its own.
fn run_inline<'a>(
    ctx: &'a AppContext,
    name: &'static str,
    id: &'a str,
    request_id: Option<Arc<str>>,
    secrets: Vec<String>,
    job: Boxed<'a, ()>,
) -> Boxed<'a, ()> {
    Box::pin(async move {
        let execution = Execution {
            name,
            id,
            attempt: 1,
            request_id: request_id.as_deref(),
        };
        let run = || performing(name, id, request_id.clone(), job);
        let run = in_process::run_inline(execution, &ctx.errors, ctx.job_scope(run));
        scrub::with_secrets_of_job(secrets, run).await
    })
}

/// Runs `job` in the background; inside a transaction, once it has committed.
fn spawn_after_commit<F>(job: impl FnOnce() -> F + Send + 'static) -> Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    #[cfg(loco_db)]
    {
        use crate::bgworker::transactional;

        if transactional::defers() {
            let start = transactional::after_commit(Box::new(move || {
                tokio::spawn(Box::pin(job()));
                Box::pin(std::future::ready(Ok(())))
            }))?;
            debug_assert!(start.is_none(), "a transaction is open");
            return Ok(());
        }
    }
    // Boxed: starting a task moves its future ten times.
    tokio::spawn(Box::pin(job()));
    Ok(())
}

/// The values of the filtered arguments of the job queued as `data`.
pub(crate) fn secrets_of(data: &Value) -> Vec<String> {
    scrub::secrets(envelope_arguments(data).unwrap_or(data))
}

fn provider(ctx: &AppContext) -> Result<&Queue> {
    ctx.queue_provider
        .as_deref()
        .ok_or(Error::QueueProviderMissing)
}

/// What the queue stores for a job: its class, queue and serialized
/// arguments (Rails' job data), and the id of the request that queues it.
fn envelope(name: &str, queue: &str, arguments: Value, request_id: Option<&str>) -> Value {
    let mut data = serde_json::json!({
        JOB_CLASS: name,
        QUEUE_NAME: queue,
    });
    data[ARGUMENTS] = arguments;
    if let Some(request_id) = request_id {
        data[REQUEST_ID] = Value::String(request_id.to_string());
    }
    data
}

/// The serialized arguments of a job [`Job::perform_later`] queued, or
/// `None` for other queued data (a job queued by Loco 1.x is its bare
/// arguments).
#[doc(hidden)]
pub fn envelope_arguments(data: &Value) -> Option<&Value> {
    let map = data.as_object()?;
    if !map.get(JOB_CLASS).is_some_and(Value::is_string) {
        return None;
    }
    map.get(ARGUMENTS)
}

/// [`envelope_arguments`] taken out of `data`, or `data` itself when it is not an envelope:
/// Loco 1.x queued bare arguments.
pub(crate) fn into_arguments(mut data: Value) -> Value {
    if envelope_arguments(&data).is_none() {
        return data;
    }
    data[ARGUMENTS].take()
}

/// The queue a job [`Job::perform_later`] queued went to.
#[doc(hidden)]
pub fn envelope_queue(data: &Value) -> Option<&str> {
    envelope_arguments(data)?;
    data.get(QUEUE_NAME).and_then(Value::as_str)
}

/// The id of the request a job was queued by, or by whose job.
#[doc(hidden)]
pub fn envelope_request_id(data: &Value) -> Option<&str> {
    envelope_arguments(data)?;
    data.get(REQUEST_ID).and_then(Value::as_str)
}

/// Runs `J` on its serialized arguments: makes them values again, then performs.
///
/// Boxed here, inside every wrapper: a job's future can be over 100 KB in a
/// debug build, and each layer around it would copy it on a 2 MB stack.
pub(crate) fn run_queued<J: Job>(ctx: &AppContext, arguments: Value) -> Boxed<'_, ()> {
    Box::pin(async move {
        let args = J::Args::deserialize_args(arguments).await?;
        J::perform(ctx, args).await
    })
}

type Connect =
    for<'a> fn(&'a Queue, &'a AppContext) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

fn connect<'a, J: Job>(
    queue: &'a Queue,
    ctx: &'a AppContext,
) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
    queue.connect_job::<J>(ctx)
}

/// The job names the app runs: `Hooks::jobs` and the framework's own. Boot
/// keeps it in `ctx.shared_store`; a context made with the builder has none,
/// and queues whatever it is given.
struct Listed(Vec<&'static str>);

/// Keeps the names `H` lists, for [`check_listed`].
pub(crate) fn keep_listed(hooks: crate::app::object::AnyApp, ctx: &AppContext) {
    let mut jobs = Jobs::new();
    hooks.jobs(&mut jobs);
    #[cfg_attr(
        not(any(feature = "mailer", feature = "notifications")),
        allow(unused_mut)
    )]
    let mut names = jobs.names;
    #[cfg(feature = "mailer")]
    {
        use crate::mailer::{DeliverMailJob, MailerWorker, MultiMailerWorker};
        names.extend([
            MailerWorker::job_name(),
            MultiMailerWorker::job_name(),
            DeliverMailJob::job_name(),
        ]);
    }
    #[cfg(feature = "notifications")]
    names.push(crate::notifications::NotificationWorker::job_name());
    ctx.shared_store.insert(Listed(names));
}

/// Refuses a job no worker would run, in every `workers.mode`: a job that
/// works in development and fails in production is found too late.
fn check_listed(ctx: &AppContext, name: &str, ty: &str) -> Result<()> {
    let listed = ctx
        .shared_store
        .get_ref::<Listed>()
        .is_none_or(|listed| listed.0.contains(&name));
    if listed {
        return Ok(());
    }
    let path = ty
        .split_once("::")
        .map_or_else(|| ty.to_string(), |(_, rest)| format!("crate::{rest}"));
    Err(Error::Message(format!(
        "the job `{name}` is not listed in `Hooks::jobs`, so no worker would run it: add \
         `jobs.register::<{path}>();` to `fn jobs` in src/app.rs"
    )))
}

/// The app's jobs, as `Hooks::jobs` lists them. A job that is not listed
/// cannot be queued: `perform_later` fails with an error that names the line to
/// add.
#[derive(Default)]
pub struct Jobs {
    names: Vec<&'static str>,
    connects: Vec<Connect>,
}

impl std::fmt::Debug for Jobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Jobs")
            .field("names", &self.names())
            .finish()
    }
}

impl Jobs {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the job `J`. Registering the same job twice is a no-op.
    pub fn register<J: Job>(&mut self) -> &mut Self {
        crate::doctor::record_job(type_name::<J>());
        let name = J::job_name();
        if !self.names.contains(&name) {
            self.names.push(name);
            self.connects.push(connect::<J>);
        }
        self
    }

    /// The registered job names, in registration order.
    #[must_use]
    pub fn names(&self) -> &[&'static str] {
        &self.names
    }

    /// Registers every listed job on `queue`, so its workers run them.
    pub(crate) async fn connect(&self, queue: &Queue, ctx: &AppContext) -> Result<()> {
        for connect in &self.connects {
            connect(queue, ctx).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Count(u32);

    impl JobArgs for Count {
        fn serialize_args(&self) -> Result<serde_json::Value> {
            Ok(serde_json::json!(self.0))
        }

        async fn deserialize_args(value: serde_json::Value) -> Result<Self> {
            serde_json::from_value(value).map(Self).map_err(Into::into)
        }
    }

    struct TallyJob;

    impl Job for TallyJob {
        type Args = Count;

        async fn perform(_ctx: &AppContext, args: Count) -> Result<()> {
            if args.0 > 0 {
                Ok(())
            } else {
                Err(Error::Message("zero".into()))
            }
        }
    }

    #[test]
    fn registers_by_type_name_once() {
        let mut jobs = Jobs::new();
        jobs.register::<TallyJob>().register::<TallyJob>();
        assert_eq!(jobs.names(), ["TallyJob"]);
    }

    #[test]
    fn the_envelope_names_class_queue_and_arguments() {
        let data = envelope("TallyJob", DEFAULT_QUEUE, serde_json::json!(3), None);
        assert_eq!(
            data,
            serde_json::json!({"job_class": "TallyJob", "queue_name": "default", "arguments": 3})
        );
        assert_eq!(envelope_arguments(&data), Some(&serde_json::json!(3)));
        assert_eq!(envelope_queue(&data), Some("default"));
        // Arguments queued by Loco 1.x are not an envelope.
        let plain = serde_json::json!({"arguments": 1});
        assert_eq!(envelope_arguments(&plain), None);
        assert_eq!(envelope_queue(&plain), None);
    }

    /// The text in the arguments of `data` is where it was before they were wrapped.
    #[test]
    fn arguments_are_moved_into_the_envelope_and_out_again() {
        let text = |arguments: &Value| arguments["body"].as_str().unwrap().as_ptr();
        let arguments = serde_json::json!({"body": "a long body"});
        let at = text(&arguments);
        let data = envelope("TallyJob", DEFAULT_QUEUE, arguments, None);
        assert_eq!(text(envelope_arguments(&data).unwrap()), at);
        assert_eq!(text(&into_arguments(data)), at);
        // Queued by Loco 1.x: the arguments alone.
        let plain = serde_json::json!({"body": "a long body"});
        let at = text(&plain);
        assert_eq!(text(&into_arguments(plain)), at);
    }

    #[test]
    fn a_queued_job_shows_its_arguments_queue_and_last_error() {
        let mut data = envelope("TallyJob", DEFAULT_QUEUE, serde_json::json!(3), None);
        data["error"] = serde_json::json!("boom");
        let job = crate::bgworker::Job {
            id: "1".into(),
            name: "TallyJob".into(),
            data,
            status: crate::bgworker::JobStatus::Failed,
            run_at: chrono::Utc::now(),
            interval: None,
            created_at: None,
            updated_at: None,
            tags: None,
            priority: 0,
            attempts: 2,
            error_message: None,
            backtrace: None,
        };
        assert_eq!(job.args(), serde_json::json!(3));
        assert_eq!(job.queue_name(), "default");
        assert_eq!(job.last_error(), Some("boom"));
    }

    #[tokio::test]
    async fn json_arguments_round_trip() {
        let value = Json(vec![1, 2]).serialize_args().unwrap();
        assert_eq!(value, serde_json::json!([1, 2]));
        let back = Json::<Vec<i32>>::deserialize_args(value).await.unwrap();
        assert_eq!(back.0, vec![1, 2]);
    }
}

#[cfg(all(test, feature = "sqlite"))]
pub(crate) mod record_tests {
    use std::{
        collections::BTreeMap,
        sync::{Arc, Mutex, PoisonError},
    };

    use loco_orm::{raw, Db, Id, Keyed};

    use super::*;
    use crate::{
        bgworker::{JobFilter, JobStatus},
        config::SqliteQueueConfig,
        tests_cfg,
    };

    #[loco_orm::model(crate = loco_orm, table_name = "job_posts")]
    pub struct Post {
        pub id: Id<Post>,
        pub title: String,
    }

    async fn posts(db: &Db) {
        titled_post(db, "saved").await;
    }

    async fn titled_post(db: &Db, title: &str) {
        raw::execute("CREATE TABLE job_posts (id INTEGER PRIMARY KEY, title TEXT NOT NULL)")
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(&format!(
            "INSERT INTO job_posts (id, title) VALUES (1, '{title}')"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }

    async fn delete_post(db: &Db) {
        raw::execute("DELETE FROM job_posts WHERE id = 1")
            .run()
            .on(db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_record_is_queued_as_its_global_id_and_found_again() {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        posts(&db).await;
        db.scope_with(|| async {
            let post = Post::find(1).await.unwrap();
            let queued = post.serialize_args().unwrap();
            assert_eq!(
                queued,
                serde_json::json!({"_aj_globalid": "gid://loco_rs/Post/1"})
            );
            let back = Post::deserialize_args(queued.clone()).await.unwrap();
            assert_eq!(back.title, "saved");

            let other = serde_json::json!({"_aj_globalid": "gid://loco_rs/User/1"});
            assert!(Post::deserialize_args(other).await.is_err());

            delete_post(&db).await;
            let gone = Post::deserialize_args(queued).await.unwrap_err();
            assert_eq!(gone.to_string(), "Couldn't find Post with 'id'=1");
        })
        .await;
    }

    static INLINE_SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    struct InlineJob;

    impl Job for InlineJob {
        type Args = Post;

        async fn perform(_ctx: &AppContext, post: Post) -> Result<()> {
            INLINE_SEEN.lock().unwrap().push(post.title);
            Ok(())
        }
    }

    #[tokio::test]
    async fn perform_later_inline_runs_on_the_record_as_stored() {
        let ctx = tests_cfg::app::get_app_context().await;
        posts(&ctx.db).await;
        assert_eq!(ctx.config.workers.mode, WorkerMode::ForegroundBlocking);
        ctx.db_scope(|| async {
            let mut post = Post::find(1).await.unwrap();
            post.title = "unsaved".into();
            InlineJob::perform_later(&ctx, &post).await.unwrap();
        })
        .await;
        assert_eq!(*INLINE_SEEN.lock().unwrap(), ["saved"]);
    }

    struct LargeJob;

    impl Job for LargeJob {
        type Args = Post;

        async fn perform(_ctx: &AppContext, _post: Post) -> Result<()> {
            let held = [0_u8; 64 * 1024];
            tokio::task::yield_now().await;
            std::hint::black_box(&held);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_large_job_is_not_copied_by_its_wrappers() {
        let ctx = tests_cfg::app::get_app_context().await;
        posts(&ctx.db).await;
        let data = ctx
            .db_scope(|| async { Post::find(1).await.unwrap().serialize_args() })
            .await
            .unwrap();
        let job = performing("large", "1", None, run_queued::<LargeJob>(&ctx, data));
        assert!(size_of_val(&job) < 4096, "{} bytes", size_of_val(&job));
        ctx.db_scope(|| job).await.unwrap();
    }

    /// Thousands of these may wait in a process, so no scope around the job may
    /// hold what is inside it twice.
    #[tokio::test]
    async fn a_waiting_job_is_a_small_future() {
        let ctx = tests_cfg::app::get_app_context().await;
        let unfinished = in_process::add("large", true);
        let job = Serialized {
            arguments: serde_json::json!({}),
            request_id: None,
            priority: None,
        };
        let id = uuid::Uuid::new_v4();
        let scopes = Scopes::here();
        let task = run_in_process(
            ctx,
            scopes,
            "large",
            run_queued::<LargeJob>,
            id,
            job,
            None,
            unfinished,
            None,
        );
        assert!(size_of_val(&task) < 1024, "{} bytes", size_of_val(&task));
    }

    struct BlockingJob;

    impl Job for BlockingJob {
        type Args = Json<()>;

        async fn perform(_ctx: &AppContext, _args: Json<()>) -> Result<()> {
            std::thread::sleep(std::time::Duration::from_secs(1));
            Ok(())
        }
    }

    #[test]
    fn a_blocking_job_of_this_process_holds_up_nothing_else() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let ctx = runtime.block_on(tests_cfg::app::get_app_context());
        in_process::tests::assert_others_run_beside(|_| {
            let job = Serialized {
                arguments: Value::Null,
                request_id: None,
                priority: None,
            };
            run_in_process(
                ctx.clone(),
                Scopes::here(),
                "blocking",
                run_queued::<BlockingJob>,
                uuid::Uuid::new_v4(),
                job,
                None,
                in_process::add("blocking", true),
                None,
            )
        });
    }

    /// What the jobs of one test did.
    #[derive(Default)]
    struct Turns {
        running: usize,
        most: usize,
        order: Vec<u32>,
    }

    static TURNS: Mutex<BTreeMap<&str, Turns>> = Mutex::new(BTreeMap::new());

    /// Records its turn under the name of its test.
    struct TurnJob;

    impl Job for TurnJob {
        type Args = Json<(String, u32)>;

        async fn perform(
            _ctx: &AppContext,
            Json((test, number)): Json<(String, u32)>,
        ) -> Result<()> {
            let update = |change: &dyn Fn(&mut Turns)| {
                let mut turns = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
                change(turns.get_mut(&*test).unwrap());
            };
            update(&|turns| {
                turns.running += 1;
                turns.most = turns.most.max(turns.running);
                turns.order.push(number);
            });
            tokio::time::sleep(Duration::from_millis(5)).await;
            update(&|turns| turns.running -= 1);
            if number % 3 == 0 {
                return Err(Error::string("no ink"));
            }
            Ok(())
        }
    }

    async fn turns_ctx(test: &'static str, limit: usize) -> AppContext {
        TURNS.lock().unwrap().insert(test, Turns::default());
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundAsync;
        ctx.config.workers.max_concurrent_jobs = std::num::NonZeroUsize::new(limit);
        ctx
    }

    /// The test's turns, once `count` jobs have run.
    async fn turns(test: &str, count: usize) -> Turns {
        for _ in 0..1000 {
            {
                let mut all = TURNS.lock().unwrap();
                let turns = all.get_mut(test).unwrap();
                if turns.order.len() == count && turns.running == 0 {
                    return std::mem::take(turns);
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("not every job of {test} ran");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn jobs_of_this_process_wait_for_their_turn() {
        let ctx = turns_ctx("limit", 3).await;
        let args = |number| Json(("limit".to_string(), number));
        TurnJob::perform_later(&ctx, &args(0)).await.unwrap();
        for number in 1..60 {
            // The limit is the app's: a clone with a change of its own shares it.
            let mut ctx = ctx.clone();
            ctx.config.workers.max_concurrent_jobs = None;
            TurnJob::perform_later(&ctx, &args(number)).await.unwrap();
        }
        let turns = turns("limit", 60).await;
        assert_eq!(turns.most, 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn jobs_of_this_process_run_in_the_order_they_were_queued() {
        let ctx = turns_ctx("order", 1).await;
        let args: Vec<_> = (0..40).map(|n| Json(("order".to_string(), n))).collect();
        TurnJob::perform_all_later(&ctx, &args).await.unwrap();
        let turns = turns("order", 40).await;
        assert_eq!(turns.most, 1);
        assert_eq!(turns.order, (0..40).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn a_delayed_job_takes_no_turn_before_its_time() {
        let ctx = turns_ctx("delay", 1).await;
        let later = TurnJob::set().wait(Duration::from_millis(300));
        let args = |number| Json(("delay".to_string(), number));
        later.perform_later(&ctx, &args(1)).await.unwrap();
        TurnJob::perform_later(&ctx, &args(2)).await.unwrap();
        assert_eq!(turns("delay", 2).await.order, [2, 1]);
    }

    static DUE_STARTED: Mutex<Option<bool>> = Mutex::new(None);

    struct DueJob;

    impl Job for DueJob {
        type Args = Json<u32>;

        async fn perform(_ctx: &AppContext, _args: Json<u32>) -> Result<()> {
            let started = in_process::tests::has_started("due");
            *DUE_STARTED.lock().unwrap() = Some(started);
            Ok(())
        }
    }

    /// Else a process that ends would not wait for it.
    #[tokio::test]
    async fn a_job_whose_time_has_passed_counts_as_started() {
        let ctx = tests_cfg::app::get_app_context().await;
        let past = ctx.clock.now() - chrono::Duration::hours(1);
        let unfinished = in_process::add("due", false);
        let job = Serialized {
            arguments: serde_json::json!(1),
            request_id: None,
            priority: None,
        };
        let (scopes, id) = (Scopes::here(), uuid::Uuid::new_v4());
        run_in_process(
            ctx,
            scopes,
            "due",
            run_queued::<DueJob>,
            id,
            job,
            Some(past),
            unfinished,
            None,
        )
        .await;
        assert_eq!(*DUE_STARTED.lock().unwrap(), Some(true));
    }

    /// Every handler that queues a job holds this future: clippy's
    /// `large_futures` refuses one of 16 KB or more in the app's code.
    #[tokio::test]
    async fn queueing_a_job_is_a_small_future() {
        let ctx = tests_cfg::app::get_app_context().await;
        posts(&ctx.db).await;
        let post = ctx
            .db_scope(|| async { Post::find(1).await.unwrap() })
            .await;
        let one = LargeJob::perform_later(&ctx, &post);
        assert!(size_of_val(&one) < 4096, "{} bytes", size_of_val(&one));
        let posts = [post.clone()];
        let all = LargeJob::perform_all_later(&ctx, &posts);
        assert!(size_of_val(&all) < 4096, "{} bytes", size_of_val(&all));
    }

    const DEPTH: u32 = 24;

    struct NestedJob;

    impl Job for NestedJob {
        type Args = Json<u32>;

        async fn perform(ctx: &AppContext, Json(left): Json<u32>) -> Result<()> {
            if left > 0 {
                Self::perform_later(ctx, &Json(left - 1)).await?;
            }
            Ok(())
        }
    }

    /// Jobs that run in the foreground are polled on the request's stack, which
    /// is a worker thread's 2 MB in an app.
    #[test]
    fn jobs_a_request_runs_inline_fit_a_worker_threads_stack() {
        use axum::{body::Body, http::Request, routing::get, Router};
        use tower::ServiceExt;

        let run = || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let ctx = tests_cfg::app::get_app_context().await;
                    let state = ctx.clone();
                    let mut app =
                        Router::new().route(
                            "/",
                            get(move || {
                                let ctx = state.clone();
                                async move {
                                    NestedJob::perform_later(&ctx, &Json(DEPTH)).await.unwrap()
                                }
                            }),
                        );
                    // Boot applies it twice.
                    for _ in 0..2 {
                        app = crate::controller::scope_requests(app, &ctx);
                    }
                    let request = Request::get("/").body(Body::empty()).unwrap();
                    app.oneshot(request).await.unwrap().status()
                })
        };
        let status = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(run)
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(status, 200);
    }

    #[tokio::test]
    async fn perform_later_without_a_queue_is_an_error() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        posts(&ctx.db).await;
        let post = ctx
            .db_scope(|| async { Post::find(1).await })
            .await
            .unwrap();
        assert!(matches!(
            InlineJob::perform_later(&ctx, &post).await,
            Err(Error::QueueProviderMissing)
        ));
    }

    static QUEUED_SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    struct QueuedJob;

    impl Job for QueuedJob {
        type Args = Post;

        fn queue() -> Option<&'static str> {
            Some("mailers")
        }

        async fn perform(_ctx: &AppContext, post: Post) -> Result<()> {
            QUEUED_SEEN.lock().unwrap().push(post.title);
            Ok(())
        }
    }

    fn queue_config(root: &std::path::Path) -> SqliteQueueConfig {
        SqliteQueueConfig {
            uri: format!("sqlite://{}?mode=rwc", root.join("queue.sqlite").display()),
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

    async fn wait_for(queue: &Queue, id: &str, status: &JobStatus) -> crate::bgworker::Job {
        for _ in 0..100 {
            if let Some(job) = queue.get_job(id).await.unwrap()
                && &job.status == status
            {
                return job;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("job {id} never reached {status:?}");
    }

    #[tokio::test]
    async fn perform_later_queues_the_id_and_a_worker_runs_the_job() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let queue = crate::bgworker::sqlt::create_provider(
            &queue_config(&tree.root),
            std::time::Duration::from_secs(5),
        )
        .await
        .unwrap();
        runs_jobs_on(Arc::new(queue), "on sqlite", true).await;
    }

    /// Queues a record job on `queue`, runs it with a worker, then lets a
    /// second one fail on a deleted row; checks what `jobs list` and `jobs
    /// show` read at each step.
    pub(crate) async fn runs_jobs_on(queue: Arc<Queue>, title: &str, counts_attempts: bool) {
        queue.setup().await.unwrap();
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(queue.clone());
        titled_post(&ctx.db, title).await;
        queue.scope_jobs_to(&ctx);
        let mut jobs = Jobs::new();
        jobs.register::<QueuedJob>().register::<InlineJob>();
        jobs.connect(&queue, &ctx).await.unwrap();

        let post = ctx
            .db_scope(|| async { Post::find(1).await })
            .await
            .unwrap();
        QueuedJob::perform_later(&ctx, &post).await.unwrap();

        let listed = queue
            .list_jobs(&JobFilter {
                queue: Some("mailers".into()),
                ..JobFilter::default()
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        let job = &listed[0];
        assert_eq!(job.name, "QueuedJob");
        assert_eq!(job.status, JobStatus::Queued);
        assert_eq!(
            job.args(),
            serde_json::json!({"_aj_globalid": "gid://loco_rs/Post/1"})
        );
        assert_eq!(job.attempts, 0);
        assert_eq!(job.last_error(), None);
        let other_queue = JobFilter {
            queue: Some("default".into()),
            ..JobFilter::default()
        };
        assert!(queue.list_jobs(&other_queue).await.unwrap().is_empty());
        let id = job.id.clone();

        let worker = {
            let queue = queue.clone();
            tokio::spawn(async move { queue.run(vec![]).await })
        };
        let done = wait_for(&queue, &id, &JobStatus::Completed).await;
        assert_eq!(done.attempts, 0);
        assert!(QUEUED_SEEN.lock().unwrap().iter().any(|seen| seen == title));

        // The row is gone by the time the next one runs: the job fails with
        // the lookup's error, and `jobs show` can tell why.
        delete_post(&ctx.db).await;
        InlineJob::perform_later(&ctx, &post).await.unwrap();
        let failed = queue
            .list_jobs(&JobFilter {
                name: Some("InlineJob".into()),
                limit: Some(1),
                ..JobFilter::default()
            })
            .await
            .unwrap();
        let failed = wait_for(&queue, &failed[0].id, &JobStatus::Failed).await;
        assert_eq!(failed.attempts, u32::from(counts_attempts));
        assert!(failed.last_error().is_some_and(|e| !e.is_empty()));
        assert_eq!(
            failed.args(),
            serde_json::json!({"_aj_globalid": "gid://loco_rs/Post/1"})
        );

        queue.shutdown().unwrap();
        let _ = worker.await;
    }

    static LATE_SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    struct LateJob;

    impl Job for LateJob {
        type Args = Json<String>;

        async fn perform(_ctx: &AppContext, Json(marker): Json<String>) -> Result<()> {
            LATE_SEEN.lock().unwrap().push(marker);
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_job_without_a_handler_fails_and_can_be_retried_once_it_has_one() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let cfg = queue_config(&tree.root);
        let before =
            crate::bgworker::sqlt::create_provider(&cfg, std::time::Duration::from_secs(5))
                .await
                .unwrap();
        let after = crate::bgworker::sqlt::create_provider(&cfg, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        fails_until_registered(Arc::new(before), Arc::new(after), "on sqlite").await;
    }

    /// Runs a worker on `before`, which does not know `LateJob`, then retries
    /// the failed job and runs a worker on `after`, which does. Both are
    /// connected to the same backend.
    pub(crate) async fn fails_until_registered(
        before: Arc<Queue>,
        after: Arc<Queue>,
        marker: &str,
    ) {
        before.setup().await.unwrap();
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(before.clone());
        let id = LateJob::perform_later(&ctx, &Json(marker.to_string()))
            .await
            .unwrap();

        let worker = {
            let queue = before.clone();
            tokio::spawn(async move { queue.run(vec![]).await })
        };
        wait_for(&before, &id, &JobStatus::Failed).await;
        before.shutdown().unwrap();
        let _ = worker.await;

        let failed = before
            .list_jobs(&JobFilter {
                status: Some(vec![JobStatus::Failed]),
                ..JobFilter::default()
            })
            .await
            .unwrap();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].id, id);
        let reason = failed[0].last_error().unwrap_or_default().to_string();
        assert!(
            reason.contains("no job named `LateJob` is registered"),
            "{reason}"
        );

        let mut jobs = Jobs::new();
        jobs.register::<LateJob>();
        ctx.queue_provider = Some(after.clone());
        jobs.connect(&after, &ctx).await.unwrap();
        assert_eq!(after.retry_failed(Some(&id)).await.unwrap(), 1);
        let worker = {
            let queue = after.clone();
            tokio::spawn(async move { queue.run(vec![]).await })
        };
        wait_for(&after, &id, &JobStatus::Completed).await;
        assert!(LATE_SEEN.lock().unwrap().iter().any(|seen| seen == marker));
        after.shutdown().unwrap();
        let _ = worker.await;
    }

    static MOVED_SEEN: Mutex<Vec<u64>> = Mutex::new(Vec::new());

    #[derive(Debug, Serialize, serde::Deserialize)]
    struct DownloadArgs {
        user: u64,
    }

    /// The `Job` a 1.x `DownloadWorker` became.
    struct DownloadJob;

    impl Job for DownloadJob {
        type Args = Json<DownloadArgs>;

        fn job_name() -> &'static str {
            "DownloadWorker"
        }

        async fn perform(_ctx: &AppContext, Json(args): Json<DownloadArgs>) -> Result<()> {
            MOVED_SEEN.lock().unwrap().push(args.user);
            Ok(())
        }
    }

    /// Jobs a 1.x app left in the queue: the bare arguments under the worker's
    /// name. One runs, one no longer decodes and one has no job of its name.
    #[tokio::test]
    async fn jobs_queued_by_1x_run_or_fail_with_the_reason() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let queue = Arc::new(
            crate::bgworker::sqlt::create_provider(
                &queue_config(&tree.root),
                std::time::Duration::from_secs(5),
            )
            .await
            .unwrap(),
        );
        queue.setup().await.unwrap();
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(queue.clone());
        let mut jobs = Jobs::new();
        jobs.register::<DownloadJob>();
        jobs.connect(&queue, &ctx).await.unwrap();

        let mut ids = Vec::new();
        for (name, args) in [
            ("DownloadWorker", serde_json::json!({"user": 7})),
            ("DownloadWorker", serde_json::json!({"user": "seven"})),
            ("ReportWorker", serde_json::json!({"user": 7})),
        ] {
            let id = queue
                .enqueue(name.to_string(), None, args, None, None)
                .await
                .unwrap();
            ids.push(id.expect("the provider returns the job's id"));
        }

        let worker = {
            let queue = queue.clone();
            tokio::spawn(async move { queue.run(vec![]).await })
        };
        wait_for(&queue, &ids[0], &JobStatus::Completed).await;
        assert_eq!(*MOVED_SEEN.lock().unwrap(), [7]);

        let undecodable = wait_for(&queue, &ids[1], &JobStatus::Failed).await;
        let reason = undecodable.last_error().unwrap_or_default().to_string();
        assert!(reason.contains("invalid type"), "{reason}");

        let unknown = wait_for(&queue, &ids[2], &JobStatus::Failed).await;
        let reason = unknown.last_error().unwrap_or_default().to_string();
        assert!(reason.contains("ReportWorker"), "{reason}");
        assert!(reason.contains("Hooks::jobs"), "{reason}");

        queue.shutdown().unwrap();
        let _ = worker.await;
    }

    #[cfg(feature = "mailer")]
    #[tokio::test]
    async fn mails_are_queued_with_their_mailers_priority() {
        use crate::mailer::{Email, Mailer, MailerOpts, MultiEmail};

        struct UrgentMailer;
        impl Mailer for UrgentMailer {
            fn opts() -> MailerOpts {
                MailerOpts {
                    priority: 200,
                    ..Default::default()
                }
            }
        }
        struct PlainMailer;
        impl Mailer for PlainMailer {}

        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let queue = Arc::new(
            crate::bgworker::sqlt::create_provider(
                &queue_config(&tree.root),
                std::time::Duration::from_secs(5),
            )
            .await
            .unwrap(),
        );
        queue.setup().await.unwrap();
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(queue.clone());

        let to_many = MultiEmail::default();
        UrgentMailer::mail("welcome", serde_json::json!({}))
            .enqueue(&ctx, to_many.clone())
            .await
            .unwrap();
        PlainMailer::mail("welcome", serde_json::json!({}))
            .enqueue(&ctx, to_many.clone())
            .await
            .unwrap();
        UrgentMailer::mail_multi(&ctx, &to_many).await.unwrap();
        UrgentMailer::deliver_email(&ctx, &Email::default())
            .await
            .unwrap();

        let mut queued: Vec<_> = queue
            .get_jobs(None, None)
            .await
            .unwrap()
            .into_iter()
            .map(|job| (job.name, job.priority))
            .collect();
        queued.sort();
        let expected = [
            ("DeliverMailJob", 100),
            ("DeliverMailJob", 200),
            ("MailerWorker", 200),
            ("MultiMailerWorker", 200),
        ];
        assert_eq!(
            queued,
            expected.map(|(name, priority)| (name.to_string(), priority))
        );
    }

    #[tokio::test]
    async fn set_chooses_the_delay_queue_priority_and_uniqueness_of_one_call() {
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let queue = Arc::new(
            crate::bgworker::sqlt::create_provider(
                &queue_config(&tree.root),
                std::time::Duration::from_secs(5),
            )
            .await
            .unwrap(),
        );
        queue.setup().await.unwrap();
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(queue.clone());

        let args = Json(DownloadArgs { user: 1 });
        let id = DownloadJob::set()
            .queue("bulk")
            .priority(7)
            .wait(std::time::Duration::from_secs(3600))
            .perform_later(&ctx, &args)
            .await
            .unwrap();
        let job = queue.get_job(&id).await.unwrap().expect("the queued job");
        assert_eq!(job.queue_name(), "bulk");
        assert_eq!(job.priority, 7);
        assert!(
            job.run_at > crate::clock::now() + std::time::Duration::from_secs(3000),
            "{job:?}"
        );

        let first = DownloadJob::set()
            .unique("download-1")
            .perform_later(&ctx, &args)
            .await
            .unwrap();
        let second = DownloadJob::set()
            .unique("download-1")
            .perform_later(&ctx, &args)
            .await
            .unwrap();
        assert_eq!(first, second);

        let batch = [
            Json(DownloadArgs { user: 1 }),
            Json(DownloadArgs { user: 2 }),
        ];
        let ids = DownloadJob::perform_all_later(&ctx, &batch).await.unwrap();
        assert_eq!(ids.len(), 2);
    }
}
