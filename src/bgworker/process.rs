//! Worker processes and their heartbeats, shared by every queue that outlives
//! the process.
//!
//! A running worker registers itself in the queue's storage under a new id and
//! claims jobs under that id. A thread of its own then records a heartbeat, so a
//! job that keeps the runtime busy cannot make a live worker look dead. Every
//! heartbeat also looks for processes that stopped sending theirs and puts the
//! jobs they had claimed back in the queue.
use std::{
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tokio::{sync::watch, task::JoinHandle, time::sleep};
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::{
    config::{ReaperConfig, WorkerProcessConfig},
    Error, Result,
};

/// Rouses the workers of this process that wait for the next look at the queue, so that a job queued
/// here starts at once. Jobs queued elsewhere are found by polling.
#[derive(Clone, Debug, Default)]
pub struct Wake(std::sync::Arc<tokio::sync::Notify>);

impl Wake {
    /// `jobs` have been queued: as many waiting workers look for one now. When none waits, the next
    /// one that would looks once more first.
    pub(super) fn jobs(&self, jobs: usize) {
        for _ in 0..jobs.min(1024) {
            self.0.notify_one();
        }
    }

    pub(super) async fn queued(&self) {
        self.0.notified().await;
    }
}

/// The id jobs are claimed under. `None` until the process is registered, and
/// a new one when the process was taken for dead and had to register again.
pub(super) type ProcessId = watch::Receiver<Option<String>>;

/// The process bookkeeping one queue storage provides.
pub(super) trait Processes: Clone + Send + Sync + 'static {
    /// Records a new process with a heartbeat of now.
    fn register(&self, id: &str) -> impl Future<Output = Result<()>> + Send;

    /// Records a heartbeat. `false` when the process is not registered (any
    /// more), because another one took it for dead.
    fn beat(&self, id: &str) -> impl Future<Output = Result<bool>> + Send;

    /// Removes the processes that count as dead and puts their jobs back in the
    /// queue, or fails those that were recovered too often. Returns how many
    /// jobs were dealt with.
    fn recover(&self, config: &WorkerProcessConfig) -> impl Future<Output = Result<u64>> + Send;

    /// Puts the jobs `id` still holds back in the queue and removes the process.
    /// Returns how many jobs went back.
    fn deregister(&self, id: &str) -> impl Future<Output = Result<u64>> + Send;
}

/// How long an aborted worker gets on top of the shutdown timeout, for a job
/// that ended right at the timeout to be recorded.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(1);

/// The longest a stopping worker waits for the queue's storage.
const DEREGISTER_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest pause between two tries to reach the queue's storage.
const MAX_RETRY_DELAY: Duration = Duration::from_secs(5);

static JOBS_STOPPED: AtomicBool = AtomicBool::new(false);

/// Whether a worker of this process gave up on a job that was still running. Code
/// of such a job may still hold a thread, which would keep the process alive.
#[cfg(feature = "cli")]
pub fn jobs_were_stopped() -> bool {
    JOBS_STOPPED.load(Ordering::Relaxed)
}

/// What the recovery writes as the error of a job it gives up on.
pub(super) fn gave_up_message(recoveries: u32) -> String {
    format!(
        "the worker process running this job died {} times in a row, so the job is not run again; \
         a job that uses too much memory or crashes the process does this",
        u64::from(recoveries) + 1
    )
}

/// Rejects settings under which a live worker would be taken for dead.
///
/// # Errors
/// When the interval is zero, or the threshold is not longer than the interval
pub(super) fn check(config: &WorkerProcessConfig) -> Result<()> {
    if config.heartbeat_interval_seconds == 0 {
        return Err(Error::string(
            "queue.process.heartbeat_interval_seconds must be at least 1",
        ));
    }
    if config.alive_threshold_seconds <= config.heartbeat_interval_seconds {
        return Err(Error::string(
            "queue.process.alive_threshold_seconds must be more than \
             queue.process.heartbeat_interval_seconds, or live workers count as dead",
        ));
    }
    Ok(())
}

/// Runs the workers `start` spawns as one registered process until `token` is
/// cancelled, then gives their jobs `shutdown_timeout` and returns what is left
/// to the queue.
///
/// `beats` builds the handle the heartbeat thread uses, on that thread: a
/// connection cannot move between runtimes.
///
/// # Errors
/// When the heartbeat thread cannot start or a worker task fails
pub(super) async fn supervise<P: Processes>(
    processes: P,
    beats: impl FnOnce() -> Result<P> + Send + 'static,
    config: &WorkerProcessConfig,
    shutdown_timeout: Duration,
    token: &CancellationToken,
    start: impl FnOnce(&CancellationToken, ProcessId) -> Vec<JoinHandle<()>>,
) -> Result<()> {
    let workers = token.child_token();
    let _stop_workers = workers.clone().drop_guard();
    let heartbeat = Heartbeat::start(beats, config.clone())?;

    let handles = start(&workers, heartbeat.id.clone());
    let aborts: Vec<_> = handles.iter().map(JoinHandle::abort_handle).collect();
    let deadline = async {
        token.cancelled().await;
        sleep(shutdown_timeout + SHUTDOWN_GRACE).await;
    };
    let result = tokio::select! {
        result = super::process_worker_handles(handles) => result,
        () = deadline => {
            JOBS_STOPPED.store(true, Ordering::Relaxed);
            tracing::warn!("a job blocks its thread and cannot be stopped");
            for abort in aborts {
                abort.abort();
            }
            Ok(())
        }
    };

    let id = heartbeat.stop().await;
    if let Some(id) = id {
        match tokio::time::timeout(DEREGISTER_TIMEOUT, processes.deregister(&id)).await {
            Ok(Ok(0)) => {}
            Ok(Ok(jobs)) => tracing::info!(jobs, "unfinished jobs returned to the queue"),
            Ok(Err(err)) => tracing::error!(
                error = %err,
                "could not return unfinished jobs to the queue; another worker recovers them"
            ),
            Err(_) => tracing::error!(
                "timed out returning unfinished jobs to the queue; another worker recovers them"
            ),
        }
    }
    result
}

/// Waits until the process is registered and returns its id, or `None` when
/// `token` is cancelled first.
pub(super) async fn registered(id: &mut ProcessId, token: &CancellationToken) -> Option<String> {
    tokio::select! {
        biased;
        () = token.cancelled() => None,
        id = id.wait_for(Option::is_some) => id.ok().and_then(|id| id.clone()),
    }
}

/// Runs a job, or stops it `timeout` after `token` is cancelled. `None` means it
/// was stopped.
pub(super) async fn run_until_shutdown<T>(
    job: impl Future<Output = T>,
    token: &CancellationToken,
    timeout: Duration,
) -> Option<T> {
    super::in_process::let_others_run().await;
    let deadline = async {
        token.cancelled().await;
        sleep(timeout).await;
    };
    tokio::select! {
        biased;
        done = job => Some(done),
        () = deadline => {
            JOBS_STOPPED.store(true, Ordering::Relaxed);
            None
        }
    }
}

/// How often a running job reports it is alive when the reaper is on: four
/// heartbeats per reaper age, so a job is only reaped after missing several.
pub(super) fn heartbeat_every(reaper: Option<&ReaperConfig>) -> Option<Duration> {
    let age_secs = u64::try_from(reaper?.age_minutes).unwrap_or(0) * 60;
    Some(Duration::from_secs((age_secs / 4).max(1)))
}

/// Runs `job` to completion, calling `beat` every `every` while it runs, if that
/// is set.
pub(super) async fn run_with_heartbeat<F: Future<Output = Result<()>>>(
    every: Option<Duration>,
    id: &str,
    beat: impl Fn() -> F,
    job: impl Future<Output = Result<()>>,
) -> Result<()> {
    let Some(every) = every else {
        return job.await;
    };
    tokio::pin!(job);
    let mut ticks = tokio::time::interval(every);
    ticks.tick().await; // the first tick fires at once; the job was only just taken
    loop {
        tokio::select! {
            result = &mut job => return result,
            _ = ticks.tick() => {
                if let Err(err) = beat().await {
                    tracing::error!(error = %err, job_id = %id, "Failed to record job heartbeat");
                }
            }
        }
    }
}

/// Repeats a write to the queue's storage while it fails for a reason that
/// passes, such as a restarting database. A job whose result is not recorded
/// would otherwise stay with a worker that is alive but no longer runs it.
///
/// # Errors
/// The error of `write` when it is not `transient`, or `token` is cancelled
pub(super) async fn persist<T, F: Future<Output = Result<T>>>(
    token: &CancellationToken,
    transient: impl Fn(&Error) -> bool,
    write: impl Fn() -> F,
) -> Result<T> {
    let mut delay = Duration::from_millis(100);
    loop {
        match write().await {
            Err(err) if transient(&err) && !token.is_cancelled() => {
                tracing::warn!(error = %err, "could not record a job's result, trying again");
                tokio::select! {
                    () = token.cancelled() => {}
                    () = sleep(delay) => {}
                }
                delay = (delay * 2).min(MAX_RETRY_DELAY);
            }
            result => return result,
        }
    }
}

/// The thread that keeps a process registered.
struct Heartbeat {
    id: ProcessId,
    stop: CancellationToken,
    _stop_on_drop: DropGuard,
    done: tokio::sync::oneshot::Receiver<()>,
}

impl Heartbeat {
    fn start<P: Processes>(
        processes: impl FnOnce() -> Result<P> + Send + 'static,
        config: WorkerProcessConfig,
    ) -> Result<Self> {
        let (publish, id) = watch::channel(None);
        let stop = CancellationToken::new();
        let (finished, done) = tokio::sync::oneshot::channel();
        let stopped = stop.clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("loco-queue-heartbeat".to_string())
            .spawn(move || {
                runtime.block_on(async {
                    match processes() {
                        Ok(processes) => {
                            stopped
                                .run_until_cancelled(keep_alive(&processes, &config, &publish))
                                .await;
                        }
                        Err(err) => {
                            tracing::error!(error = %err, "cannot send worker heartbeats");
                            stopped.cancelled().await;
                        }
                    }
                });
                // Keep the id readable until the thread is done with it.
                let _ = finished.send(());
                drop(publish);
            })?;
        Ok(Self {
            id,
            _stop_on_drop: stop.clone().drop_guard(),
            stop,
            done,
        })
    }

    /// Stops the heartbeat and returns the id the process had last.
    async fn stop(self) -> Option<String> {
        self.stop.cancel();
        let _ = tokio::time::timeout(DEREGISTER_TIMEOUT, self.done).await;
        self.id.borrow().clone()
    }
}

/// Registers the process, then sends a heartbeat and recovers the jobs of dead
/// processes at every interval.
async fn keep_alive<P: Processes>(
    processes: &P,
    config: &WorkerProcessConfig,
    publish: &watch::Sender<Option<String>>,
) {
    let interval = Duration::from_secs(config.heartbeat_interval_seconds);
    loop {
        let current = publish.borrow().clone();
        let alive = match &current {
            Some(id) => processes.beat(id).await,
            None => Ok(false),
        };
        let beat = match alive {
            Ok(true) => Ok(()),
            Ok(false) => {
                if current.is_some() {
                    tracing::warn!(
                        "this worker was taken for dead and its jobs went back to the queue; \
                         registering again"
                    );
                }
                let id = ulid::Ulid::new().to_string();
                match processes.register(&id).await {
                    Ok(()) => {
                        publish.send_replace(Some(id));
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
            }
            Err(err) => Err(err),
        };
        if let Err(err) = beat {
            tracing::error!(error = %err, "could not record the worker heartbeat");
            sleep(interval.min(MAX_RETRY_DELAY)).await;
            continue;
        }
        match processes.recover(config).await {
            Ok(0) => {}
            Ok(jobs) => tracing::warn!(jobs, "recovered the jobs of dead workers"),
            Err(err) => {
                tracing::error!(error = %err, "could not recover the jobs of dead workers");
            }
        }
        sleep(interval).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{super::in_process::tests::assert_others_run_beside, *};

    #[test]
    fn a_blocking_job_of_a_worker_holds_up_nothing_else() {
        assert_others_run_beside(|job| async move {
            run_until_shutdown(job, &CancellationToken::new(), Duration::ZERO).await;
        });
    }
}
