//! The queue a test app runs on (Rails' `:test` queue adapter).
//!
//! Every job a test queues is recorded. Under `workers.mode:
//! ForegroundBlocking` (the test config the starters write) it also runs
//! before `perform_later` returns, as Rails' adapter does with
//! `perform_enqueued_jobs = true`; under `BackgroundQueue` it waits until the
//! test calls [`TestApp::perform_enqueued_jobs`](super::app::TestApp::perform_enqueued_jobs).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::{
    bgworker::{Job, JobHandler, JobStatus, NewJob, QueueProvider},
    Result,
};

/// A job a test queued.
#[derive(Clone, Debug)]
pub struct EnqueuedJob {
    /// Its id on the test queue.
    pub id: String,
    /// The [`job_name`](crate::jobs::Job::job_name) of its type.
    pub name: String,
    /// The queue it went to (`default` when it named none).
    pub queue: String,
    /// Its arguments as queued: a record as its id.
    pub args: Value,
    /// When it is due; `None` for as soon as possible.
    pub run_at: Option<DateTime<Utc>>,
    data: Value,
}

#[derive(Default)]
struct State {
    next_id: u64,
    enqueued: Vec<EnqueuedJob>,
    performed: Vec<EnqueuedJob>,
    pending: Vec<EnqueuedJob>,
}

/// The in-memory queue behind a [`boot_test`](super::app::boot_test) app.
pub(crate) struct TestQueue {
    inline: bool,
    state: Mutex<State>,
    handlers: Mutex<HashMap<String, Arc<JobHandler>>>,
}

impl TestQueue {
    /// A queue that runs each job as it is queued when `inline`, and keeps it
    /// for [`TestQueue::perform_enqueued`] otherwise.
    pub(crate) fn new(inline: bool) -> Self {
        Self {
            inline,
            state: Mutex::new(State::default()),
            handlers: Mutex::new(HashMap::new()),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every job queued so far, oldest first.
    pub(crate) fn enqueued(&self) -> Vec<EnqueuedJob> {
        self.state().enqueued.clone()
    }

    /// Every job run so far, oldest first.
    pub(crate) fn performed(&self) -> Vec<EnqueuedJob> {
        self.state().performed.clone()
    }

    /// Forgets every job queued or run so far (Rails' `clear_enqueued_jobs`
    /// and `clear_performed_jobs`).
    pub(crate) fn clear_recorded(&self) {
        let mut state = self.state();
        state.enqueued.clear();
        state.performed.clear();
        state.pending.clear();
    }

    /// Forgets the registered handlers, and with them the context they hold.
    pub(crate) fn release_handlers(&self) {
        let handlers =
            std::mem::take(&mut *self.handlers.lock().unwrap_or_else(PoisonError::into_inner));
        drop(handlers);
    }

    /// Runs the jobs waiting to run, and those they queue in turn, until none
    /// is left; how many ran.
    pub(crate) async fn perform_enqueued(&self) -> Result<usize> {
        let mut ran = 0;
        loop {
            let next = {
                let mut state = self.state();
                if state.pending.is_empty() {
                    break;
                }
                state.pending.remove(0)
            };
            self.perform(next).await?;
            ran += 1;
        }
        Ok(ran)
    }

    async fn perform(&self, job: EnqueuedJob) -> Result<()> {
        let handler = self
            .handlers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&job.name)
            .cloned()
            .ok_or_else(|| crate::bgworker::unregistered(&job.name))?;
        let run = handler(job.id.clone(), job.data.clone());
        self.state().performed.push(job);
        run.await
    }

    async fn record(
        &self,
        name: String,
        queue: Option<String>,
        data: Value,
        run_at: Option<DateTime<Utc>>,
    ) -> Result<Option<String>> {
        let id = self.next_id();
        self.record_as(id, name, queue, data, run_at).await
    }

    fn next_id(&self) -> String {
        let mut state = self.state();
        state.next_id += 1;
        state.next_id.to_string()
    }

    async fn record_as(
        &self,
        id: String,
        name: String,
        queue: Option<String>,
        data: Value,
        run_at: Option<DateTime<Utc>>,
    ) -> Result<Option<String>> {
        let job = {
            let mut state = self.state();
            let queue = crate::jobs::envelope_queue(&data)
                .map(str::to_string)
                .or(queue)
                .unwrap_or_else(|| crate::jobs::DEFAULT_QUEUE.to_string());
            let job = EnqueuedJob {
                id,
                name,
                queue,
                args: crate::jobs::envelope_arguments(&data)
                    .cloned()
                    .unwrap_or_else(|| data.clone()),
                run_at,
                data,
            };
            state.enqueued.push(job.clone());
            if !self.inline {
                state.pending.push(job.clone());
            }
            job
        };
        let id = job.id.clone();
        if self.inline {
            self.perform(job).await?;
        }
        Ok(Some(id))
    }
}

#[async_trait]
impl QueueProvider for TestQueue {
    async fn enqueue(
        &self,
        class: String,
        queue: Option<String>,
        args: Value,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
    ) -> Result<Option<String>> {
        self.record(class, queue, args, None).await
    }

    async fn enqueue_at(
        &self,
        class: String,
        queue: Option<String>,
        args: Value,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        self.record(class, queue, args, Some(run_at)).await
    }

    async fn enqueue_unique(
        &self,
        class: String,
        queue: Option<String>,
        args: Value,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        _key: String,
    ) -> Result<Option<String>> {
        self.record(class, queue, args, None).await
    }

    fn prepare(&self, job: &mut NewJob) -> Result<()> {
        job.id = Some(self.next_id());
        Ok(())
    }

    async fn enqueue_deferred(&self, jobs: Vec<NewJob>) -> Result<()> {
        for job in jobs {
            let id = job.id.unwrap_or_else(|| self.next_id());
            self.record_as(id, job.class, job.queue, job.args, job.run_at)
                .await?;
        }
        Ok(())
    }

    async fn register_handler(&self, name: String, handler: JobHandler) -> Result<()> {
        self.handlers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name, Arc::new(handler));
        Ok(())
    }

    async fn set_retry_policy(
        &self,
        _name: String,
        _policy: crate::bgworker::RetryPolicy,
    ) -> Result<()> {
        Ok(())
    }

    async fn run(&self, _tags: Vec<String>) -> Result<()> {
        Ok(())
    }

    async fn setup(&self) -> Result<()> {
        Ok(())
    }

    async fn clear(&self) -> Result<()> {
        self.state().pending.clear();
        Ok(())
    }

    async fn ping(&self) -> Result<()> {
        Ok(())
    }

    async fn get_jobs(
        &self,
        status: Option<&Vec<JobStatus>>,
        _age_days: Option<i64>,
    ) -> Result<Vec<Job>> {
        if status.is_some_and(|status| !status.contains(&JobStatus::Queued)) {
            return Ok(Vec::new());
        }
        let now = Utc::now();
        Ok(self
            .state()
            .pending
            .iter()
            .map(|job| Job {
                id: job.id.clone(),
                name: job.name.clone(),
                data: job.data.clone(),
                status: JobStatus::Queued,
                run_at: job.run_at.unwrap_or(now),
                interval: None,
                created_at: Some(now),
                updated_at: Some(now),
                tags: None,
                priority: 0,
                attempts: 0,
                error_message: None,
                backtrace: None,
            })
            .collect())
    }

    async fn cancel_jobs_by_name(&self, name: &str) -> Result<()> {
        self.state().pending.retain(|job| job.name != name);
        Ok(())
    }

    async fn clear_by_status(&self, status: Vec<JobStatus>) -> Result<()> {
        if status.contains(&JobStatus::Queued) {
            self.state().pending.clear();
        }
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
        "test queue".to_string()
    }

    fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}
