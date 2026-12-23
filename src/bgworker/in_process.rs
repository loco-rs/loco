//! The jobs `BackgroundAsync` runs inside the app's own process.
//!
//! They live only as long as the process, so a process that ends gives them a
//! moment to finish and names in the log every job it did not finish.

use std::{collections::BTreeMap, future::Future, sync::Mutex, time::Duration};

use futures_util::FutureExt as _;
use tokio::sync::Notify;

use crate::{Error, Result};

/// How long an ending process waits for its running jobs, as a queue worker
/// does by default (`queue.process.shutdown_timeout_seconds`).
#[cfg(feature = "cli")]
const PATIENCE: Duration = Duration::from_secs(5);

static JOBS: Jobs = Jobs::new();

/// The unfinished jobs of this process.
struct Jobs {
    unfinished: Mutex<State>,
    changed: Notify,
}

struct State {
    next: u64,
    /// Name, and whether the job has started: a delayed one waits for its time.
    jobs: BTreeMap<u64, (&'static str, bool)>,
}

/// One unfinished job; dropping it marks the job as finished.
pub struct Unfinished {
    jobs: &'static Jobs,
    id: u64,
}

impl Jobs {
    const fn new() -> Self {
        Self {
            unfinished: Mutex::new(State {
                next: 0,
                jobs: BTreeMap::new(),
            }),
            changed: Notify::const_new(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.unfinished
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn add(&'static self, name: &'static str, started: bool) -> Unfinished {
        let mut state = self.state();
        let id = state.next;
        state.next += 1;
        state.jobs.insert(id, (name, started));
        Unfinished { jobs: self, id }
    }

    /// Waits at most `patience` for the started jobs, and gives the names of
    /// the jobs that are not finished then.
    #[cfg(any(feature = "cli", test))]
    async fn finish(&self, patience: Duration) -> Vec<&'static str> {
        let idle = async {
            loop {
                let changed = self.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if !self.state().jobs.values().any(|(_, started)| *started) {
                    break;
                }
                changed.await;
            }
        };
        // When the time is up, what is left is reported below.
        let _ = tokio::time::timeout(patience, idle).await;
        self.state().jobs.values().map(|(name, _)| *name).collect()
    }
}

impl Unfinished {
    /// The time a delayed job waited for has come.
    pub fn start(&self) {
        if let Some((_, started)) = self.jobs.state().jobs.get_mut(&self.id) {
            *started = true;
        }
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        self.jobs.state().jobs.remove(&self.id);
        self.jobs.changed.notify_waiters();
    }
}

/// Counts the job `name` as unfinished until the result is dropped.
pub fn add(name: &'static str, started: bool) -> Unfinished {
    JOBS.add(name, started)
}

/// Runs a job and logs its failure, a panic included.
pub async fn run(name: &'static str, job: impl Future<Output = Result<()>>) {
    let result = std::panic::AssertUnwindSafe(job)
        .catch_unwind()
        .await
        .unwrap_or_else(|panic| {
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("unknown panic");
            Err(Error::Message(format!("the job panicked: {message}")))
        });
    if let Err(err) = result {
        tracing::error!(job = name, error = %err, "job failed");
    }
}

/// Before the process ends: waits a moment for the running jobs, then logs the
/// ones that are lost. A signal to stop ends the wait.
#[cfg(feature = "cli")]
pub async fn finish() {
    if JOBS.state().jobs.is_empty() {
        return;
    }
    let lost = tokio::select! {
        lost = JOBS.finish(PATIENCE) => lost,
        () = crate::boot::shutdown_signal() => JOBS.finish(Duration::ZERO).await,
    };
    for job in lost {
        tracing::error!(
            job,
            "job lost: the process ended before the job had finished. Use `workers.mode: \
             BackgroundQueue` for jobs that must survive"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Log(std::sync::Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("the log").extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn a_panicking_job_is_logged_as_failed() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        run("Broken", async { panic!("out of paper") }).await;
        drop(guard);

        let log = String::from_utf8(log.0.lock().expect("the log").clone()).expect("text");
        assert!(log.contains("job failed"), "{log}");
        assert!(log.contains("Broken"), "{log}");
        assert!(log.contains("out of paper"), "{log}");
    }

    fn jobs() -> &'static Jobs {
        Box::leak(Box::new(Jobs::new()))
    }

    #[tokio::test(start_paused = true)]
    async fn an_ending_process_waits_for_a_running_job() {
        let jobs = jobs();
        let job = jobs.add("Mail", true);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            drop(job);
        });

        let started = tokio::time::Instant::now();
        assert!(jobs.finish(Duration::from_secs(5)).await.is_empty());
        assert_eq!(started.elapsed().as_secs(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn an_ending_process_names_the_jobs_it_did_not_finish() {
        let jobs = jobs();
        let _slow = jobs.add("Slow", true);
        let _later = jobs.add("Later", false);

        assert_eq!(jobs.finish(Duration::from_secs(5)).await, ["Slow", "Later"]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_ending_process_does_not_wait_for_a_job_that_is_not_due() {
        let jobs = jobs();
        let later = jobs.add("Later", false);

        let started = tokio::time::Instant::now();
        assert_eq!(jobs.finish(Duration::from_secs(5)).await, ["Later"]);
        assert_eq!(started.elapsed().as_secs(), 0);

        later.start();
        assert_eq!(jobs.finish(Duration::from_secs(5)).await, ["Later"]);
        assert_eq!(started.elapsed().as_secs(), 5);
    }
}
