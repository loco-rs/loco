//! The jobs `BackgroundAsync` runs inside the app's own process.
//!
//! They live only as long as the process, so a process that ends gives them a
//! moment to finish and names in the log every job it did not finish.

#[cfg(any(feature = "cli", test))]
use std::time::Duration;
use std::{
    collections::BTreeMap,
    future::Future,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
    },
};

#[cfg(feature = "cli")]
use std::time::Instant;

use futures_util::{future::BoxFuture, FutureExt as _};
use tokio::sync::{AcquireError, Notify, OwnedSemaphorePermit, Semaphore};

use super::execution::Execution;
use crate::{error_reporter::ErrorReporter, instrumentation::scrub, Error, Result};

/// The config's `shutdown_timeout` in milliseconds, for a process that ends.
#[cfg(feature = "cli")]
static LIMIT: AtomicU64 = AtomicU64::new(25_000);

/// When the signal to stop came.
#[cfg(feature = "cli")]
static STOPPED_AT: OnceLock<Instant> = OnceLock::new();

static JOBS: Jobs = Jobs::new();

/// The unfinished jobs of this process.
struct Jobs {
    next: AtomicU64,
    /// In parts, so that threads seldom wait for each other.
    parts: [Part; PARTS],
    /// Set once the process ends: until then nobody waits for `changed`.
    ending: AtomicBool,
    changed: Notify,
}

const PARTS: usize = 16;

/// By id: the name, and whether the job is due: it runs, or waits for its turn.
/// A delayed one waits for its time.
type Names = BTreeMap<u64, (&'static str, bool)>;

/// On a cache line of its own.
#[repr(align(64))]
struct Part(Mutex<Names>);

/// One unfinished job; dropping it marks the job as finished.
pub struct Unfinished {
    jobs: &'static Jobs,
    id: u64,
}

impl Jobs {
    const fn new() -> Self {
        Self {
            next: AtomicU64::new(0),
            parts: [const { Part(Mutex::new(BTreeMap::new())) }; PARTS],
            ending: AtomicBool::new(false),
            changed: Notify::const_new(),
        }
    }

    /// The part that has the job `id`.
    fn part_of(&self, id: u64) -> MutexGuard<'_, Names> {
        #[allow(clippy::cast_possible_truncation)] // only the last bits count
        self.parts[id as usize % PARTS].lock()
    }

    fn add(&'static self, name: &'static str, started: bool) -> Unfinished {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.part_of(id).insert(id, (name, started));
        Unfinished { jobs: self, id }
    }

    /// The unfinished jobs, in the order they were queued.
    #[cfg(any(feature = "cli", test))]
    fn unfinished(&self) -> Names {
        self.parts
            .iter()
            .flat_map(|part| part.lock().clone())
            .collect()
    }

    /// Waits at most `patience` for the started jobs, and gives the names of
    /// the jobs that are not finished then.
    #[cfg(any(feature = "cli", test))]
    async fn finish(&self, patience: Duration) -> Vec<&'static str> {
        // A job that ends takes the lock of its part and then reads this: it
        // is seen as ended below, or it sees this.
        self.ending.store(true, Ordering::SeqCst);
        let idle = async {
            loop {
                let changed = self.changed.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if !self.unfinished().values().any(|(_, started)| *started) {
                    break;
                }
                changed.await;
            }
        };
        // When the time is up, what is left is reported below.
        let _ = tokio::time::timeout(patience, idle).await;
        self.unfinished().values().map(|(name, _)| *name).collect()
    }
}

impl Part {
    fn lock(&self) -> MutexGuard<'_, Names> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Unfinished {
    /// The time a delayed job waited for has come.
    pub fn start(&self) {
        if let Some((_, started)) = self.jobs.part_of(self.id).get_mut(&self.id) {
            *started = true;
        }
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        self.jobs.part_of(self.id).remove(&self.id);
        if self.jobs.ending.load(Ordering::SeqCst) {
            self.jobs.changed.notify_waiters();
        }
    }
}

/// How many jobs of an app run at once, shared by the clones of its context.
#[derive(Clone, Default)]
pub struct Slots(Arc<OnceLock<Arc<Semaphore>>>);

/// A job's place among the running ones, or in the line for one.
pub enum Slot {
    Held(OwnedSemaphorePermit),
    Waiting(BoxFuture<'static, Result<OwnedSemaphorePermit, AcquireError>>),
}

impl Slots {
    /// A slot, or a place in the line for one: they are given out in the order
    /// of these calls. The first call sets how many there are.
    pub fn line_up(&self, limit: impl FnOnce() -> usize) -> Slot {
        let slots = self
            .0
            .get_or_init(|| Arc::new(Semaphore::new(limit().min(Semaphore::MAX_PERMITS))));
        // A free slot is given to whoever waits first, so none is free here
        // while another job waits.
        if let Ok(slot) = slots.clone().try_acquire_owned() {
            return Slot::Held(slot);
        }
        // The first poll takes the place. Unconstrained: a task that queued many
        // jobs without a pause would otherwise be told to wait instead.
        let mut slot = tokio::task::unconstrained(slots.clone().acquire_owned()).boxed();
        match (&mut slot).now_or_never() {
            Some(Ok(slot)) => Slot::Held(slot),
            _ => Slot::Waiting(slot),
        }
    }
}

impl Slot {
    /// Waits for the job's turn. The next job has its turn when the result is
    /// dropped.
    pub async fn turn(self) -> Option<OwnedSemaphorePermit> {
        match self {
            Self::Held(slot) => Some(slot),
            // `Slots` are never closed, which is the only error.
            Self::Waiting(slot) => slot.await.ok(),
        }
    }
}

/// Counts the job `name` as unfinished until the result is dropped.
pub fn add(name: &'static str, started: bool) -> Unfinished {
    JOBS.add(name, started)
}

/// Gives the runtime's other tasks a turn before a job starts, because the job may block its thread.
///
/// Two things would wait for as long as it does. A task woken last on this thread is next in line
/// here, and no other thread takes it over. And when this thread was the one waiting for sockets and
/// timers, no other does so until one is woken. The yield runs the first and wakes another thread.
pub async fn let_others_run() {
    tokio::task::yield_now().await;
}

/// Runs a job; its failure, a panic included, is logged and reported. Call [`let_others_run`]
/// first.
pub fn run(
    execution: Execution<'_>,
    errors: &ErrorReporter,
    job: impl Future<Output = Result<()>>,
) -> impl Future<Output = ()> {
    // Logged and reported there, and nobody waits for the job.
    settle(execution, errors, job).map(drop)
}

/// Runs a job for a caller that waits for it: [`run`], and the caller gets the
/// error or the panic too.
pub fn run_inline(
    execution: Execution<'_>,
    errors: &ErrorReporter,
    job: impl Future<Output = Result<()>>,
) -> impl Future<Output = Result<()>> {
    settle(execution, errors, job)
        .map(|result| result.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
}

/// Not an `async fn`, which would hold the job twice: thousands may wait.
fn settle(
    execution: Execution<'_>,
    errors: &ErrorReporter,
    job: impl Future<Output = Result<()>>,
) -> impl Future<Output = std::thread::Result<Result<()>>> {
    let run = std::panic::AssertUnwindSafe(job).catch_unwind();
    run.inspect(move |result| match result {
        Ok(Ok(())) => {}
        Ok(Err(err)) => execution.failed(Some(errors), err),
        Err(panic) => {
            let message = scrub::panic_message(&**panic).unwrap_or("unknown panic");
            let err = Error::Message(format!("the job panicked: {message}"));
            execution.failed(Some(errors), &err);
        }
    })
}

/// Sets how long an ending process waits for its running jobs: the config's
/// `shutdown_timeout`, in milliseconds.
#[cfg(feature = "cli")]
pub fn set_limit(shutdown_timeout: u64) {
    LIMIT.store(shutdown_timeout, Ordering::Relaxed);
}

/// The signal to stop came now, and the limit counts from here.
#[cfg(feature = "cli")]
pub fn stopping() {
    let _ = STOPPED_AT.set(Instant::now());
}

/// What is left of `limit` at `now`, counted from the signal to stop if there was one.
#[cfg(feature = "cli")]
fn time_left(limit: Duration, stopped_at: Option<Instant>, now: Instant) -> Duration {
    stopped_at.map_or(limit, |at| limit.saturating_sub(now.duration_since(at)))
}

/// Before the process ends: waits for the running jobs until the shutdown limit,
/// then logs the ones that are lost. A signal to stop ends the wait.
#[cfg(feature = "cli")]
pub async fn finish() {
    if JOBS.unfinished().is_empty() {
        return;
    }
    let limit = Duration::from_millis(LIMIT.load(Ordering::Relaxed));
    let left = time_left(limit, STOPPED_AT.get().copied(), Instant::now());
    let lost = tokio::select! {
        lost = JOBS.finish(left) => lost,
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
pub mod tests {
    use std::{pin::Pin, sync::Arc};

    use tokio::time::sleep;

    use super::*;

    /// Runs a job that blocks its thread with `run`, and checks that a timer and a task woken right
    /// before the job do not wait for it.
    pub fn assert_others_run_beside<F: Future<Output = ()> + Send + 'static>(
        run: impl Fn(Pin<Box<dyn Future<Output = Result<()>> + Send>>) -> F,
    ) {
        const LONG: Duration = Duration::from_secs(1);

        for what in ["the timer", "the woken task"] {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();
            let woken = Arc::new(Notify::new());
            let (done, ended) = std::sync::mpsc::channel();
            let start = std::time::Instant::now();
            let wake = woken.clone();
            runtime.spawn(async move {
                if what == "the timer" {
                    sleep(Duration::from_millis(200)).await;
                } else {
                    woken.notified().await;
                }
                done.send(start.elapsed()).unwrap();
            });
            let job = run(Box::pin(async {
                std::thread::sleep(LONG);
                Ok(())
            }));
            runtime.spawn(async move {
                // The thread that waits for timers wakes this task, and runs the job.
                sleep(Duration::from_millis(100)).await;
                if what == "the woken task" {
                    wake.notify_one();
                }
                job.await;
            });
            // This thread wakes none of the runtime's while the job runs.
            let took = ended.recv().unwrap();
            assert!(took < LONG / 2, "{what} waited {took:?}");
        }
    }

    #[test]
    fn a_blocking_job_holds_up_nothing_else() {
        assert_others_run_beside(|job| async move {
            let execution = Execution {
                name: "Slow",
                id: "7",
                attempt: 1,
                request_id: None,
            };
            let_others_run().await;
            run(execution, &ErrorReporter::default(), job).await;
        });
    }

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
        let execution = Execution {
            name: "Broken",
            id: "7",
            attempt: 1,
            request_id: None,
        };
        let job = async { panic!("out of paper") };
        run(execution, &ErrorReporter::default(), job).await;
        drop(guard);

        let log = String::from_utf8(log.0.lock().expect("the log").clone()).expect("text");
        assert!(log.contains("Job failed"), "{log}");
        assert!(log.contains("Broken"), "{log}");
        assert!(log.contains("out of paper"), "{log}");
    }

    /// Whether an unfinished job `name` of this process has started.
    #[cfg(feature = "sqlite")]
    pub fn has_started(name: &str) -> bool {
        let jobs = JOBS.unfinished();
        jobs.values().any(|job| *job == (name, true))
    }

    #[tokio::test]
    async fn slots_are_given_out_in_the_order_of_the_calls() {
        const JOBS: usize = 500;

        let slots = Slots::default();
        let (done, mut order) = tokio::sync::mpsc::unbounded_channel();
        // More calls in one go than a task may make before it is told to pause.
        for job in 0..JOBS {
            let slot = slots.line_up(|| 1);
            let done = done.clone();
            tokio::spawn(async move {
                // The later ones ask first.
                sleep(Duration::from_millis((JOBS - job) as u64 / 50)).await;
                let _slot = slot.turn().await.unwrap();
                done.send(job).unwrap();
            });
        }
        drop(done);
        for job in 0..JOBS {
            assert_eq!(order.recv().await, Some(job));
        }
    }

    #[tokio::test]
    async fn a_job_that_gives_up_its_place_or_panics_frees_the_slot() {
        let slots = Slots::default();
        let first = slots.line_up(|| 1);
        let second = slots.line_up(|| 1);
        let third = slots.line_up(|| 1);
        assert!(matches!(first, Slot::Held(_)));
        assert!(matches!(third, Slot::Waiting(_)));
        drop(second);
        let running = tokio::spawn(async move {
            let _slot = first.turn().await;
            panic!("out of paper");
        });
        running.await.unwrap_err();
        assert!(third.turn().await.is_some());
        assert!(matches!(slots.line_up(|| 1), Slot::Held(_)));
    }

    fn jobs() -> &'static Jobs {
        Box::leak(Box::new(Jobs::new()))
    }

    #[cfg(feature = "cli")]
    #[test]
    fn the_limit_counts_from_the_signal() {
        let limit = Duration::from_secs(25);
        let signal = Instant::now();
        let at = |seconds| signal + Duration::from_secs(seconds);
        assert_eq!(time_left(limit, None, at(10)), limit);
        assert_eq!(time_left(limit, Some(signal), at(10)).as_secs(), 15);
        assert_eq!(time_left(limit, Some(signal), at(30)), Duration::ZERO);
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
