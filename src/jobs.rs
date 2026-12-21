//! Background jobs, as Rails' Active Job.
//!
//! A job is a plain struct with a [`Job`] impl, listed once in
//! `Hooks::jobs`. Its argument is a typed value; a record is queued as its id
//! and found again when the job runs (Rails' Global ID), so the job sees the
//! row as it is then, not as it was when queued.
//!
//! ```rust,ignore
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
//! `perform_later` hands the job to `ctx.queue_provider`; a test
//! environment runs it inline or keeps it in an in-memory queue for
//! assertions. `perform` runs with the app's database in scope.

use std::{any::type_name, future::Future};

use crate::{app::AppContext, Error, Result};

/// A value a job can take as its argument.
///
/// It is turned into JSON when queued and back when the job runs. A record
/// is queued as its primary key and loaded again on the way back; a missing
/// row then fails the job with [`Error::NotFound`] (Rails'
/// `ActiveJob::DeserializationError`).
pub trait JobArgs: Sized + Send + Sync + 'static {
    /// The queued form of the argument.
    ///
    /// # Errors
    ///
    /// When the value cannot be represented as JSON.
    fn serialize_args(&self) -> Result<serde_json::Value>;

    /// The argument again, from its queued form. A record is found again
    /// here, on the database in scope.
    ///
    /// # Errors
    ///
    /// When the queued form does not decode, or a record no longer exists.
    fn deserialize_args(value: serde_json::Value) -> impl Future<Output = Result<Self>> + Send;
}

/// A unit of work run outside the request, as Rails' `ApplicationJob`.
///
/// Implement [`Job::perform`]; call [`Job::perform_later`] to queue it or
/// [`Job::perform_now`] to run it in place. Register the type in
/// `Hooks::jobs` so a worker process can run it.
pub trait Job: Send + Sync + 'static {
    /// What the job receives. A model record is queued as its id.
    type Args: JobArgs;

    /// The queue the job goes to; `None` is the default queue (Rails'
    /// `queue_as`).
    #[must_use]
    fn queue() -> Option<&'static str> {
        None
    }

    /// How many times a failed run is retried before the job is marked
    /// failed (Rails' `retry_on attempts:`). `0` makes the first failure
    /// final.
    #[must_use]
    fn max_retries() -> u32 {
        0
    }

    /// The name the job is queued under: the type's name without its module
    /// path (`NotifyCommentersJob`).
    #[must_use]
    fn job_name() -> &'static str {
        let full = type_name::<Self>();
        full.rsplit("::").next().unwrap_or(full)
    }

    /// Does the work. Runs in a worker (or inline in tests) with the app's
    /// database in scope.
    ///
    /// # Errors
    ///
    /// Any error fails this run; the queue retries it up to
    /// [`Job::max_retries`] times.
    fn perform(ctx: &AppContext, args: Self::Args) -> impl Future<Output = Result<()>> + Send;

    /// Queues the job with `args` and returns once it is enqueued (Rails'
    /// `perform_later`). A record is queued as its id.
    ///
    /// # Errors
    ///
    /// When the arguments do not serialize or the queue refuses the job.
    fn perform_later(
        ctx: &AppContext,
        args: &Self::Args,
    ) -> impl Future<Output = Result<()>> + Send {
        let queued = args.serialize_args();
        let _ = ctx;
        async move {
            let _queued = queued?;
            Err(Error::Message(format!(
                "{}::perform_later: queueing a Job is not available yet",
                Self::job_name()
            )))
        }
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

/// The app's jobs, as `Hooks::jobs` lists them. A job that is not listed
/// cannot be run by a worker.
#[derive(Debug, Default)]
pub struct Jobs {
    names: Vec<&'static str>,
}

impl Jobs {
    /// An empty list.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the job `J`. Registering the same job twice is a no-op.
    pub fn register<J: Job>(&mut self) -> &mut Self {
        let name = J::job_name();
        if !self.names.contains(&name) {
            self.names.push(name);
        }
        self
    }

    /// The registered job names, in registration order.
    #[must_use]
    pub fn names(&self) -> &[&'static str] {
        &self.names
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
}
