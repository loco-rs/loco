//! What a worker does when it dies, stops or starts, on every queue this build
//! has.

use std::{
    any::Any,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use serde_json::json;

use super::{Job, JobHandler, JobStatus, Queue};
use crate::Result;

/// How long anything here may take before the test fails.
const PATIENCE: Duration = Duration::from_secs(40);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    #[cfg(feature = "sqlite")]
    Sqlite,
    #[cfg(feature = "postgres")]
    Postgres,
    #[cfg(feature = "redis")]
    Redis,
}

struct Backend {
    kind: Kind,
    uri: String,
    /// How long the jobs of a stopping worker may take to finish.
    stop: Duration,
    _keep: Box<dyn Any>,
}

const KINDS: &[Kind] = &[
    #[cfg(feature = "sqlite")]
    Kind::Sqlite,
    #[cfg(feature = "postgres")]
    Kind::Postgres,
    #[cfg(feature = "redis")]
    Kind::Redis,
];

/// A queue at `uri`; `process` is its `process:` settings, null for none. Running
/// jobs get `stop` to finish.
async fn queue(kind: Kind, uri: &str, process: &serde_json::Value, stop: Duration) -> Queue {
    let mut config = json!({ "uri": uri, "num_workers": 1 });
    if !process.is_null() {
        config["process"] = process.clone();
    }
    match kind {
        #[cfg(feature = "sqlite")]
        Kind::Sqlite => {
            super::sqlt::create_provider(&serde_json::from_value(config).unwrap(), stop)
                .await
                .unwrap()
        }
        #[cfg(feature = "postgres")]
        Kind::Postgres => {
            super::pg::create_provider(&serde_json::from_value(config).unwrap(), stop)
                .await
                .unwrap()
        }
        #[cfg(feature = "redis")]
        Kind::Redis => {
            super::redis::create_provider(&serde_json::from_value(config).unwrap(), stop)
                .await
                .unwrap()
        }
    }
}

impl Backend {
    /// A fresh, empty queue storage.
    async fn new(kind: Kind) -> Self {
        let (uri, keep): (String, Box<dyn Any>) = match kind {
            #[cfg(feature = "sqlite")]
            Kind::Sqlite => {
                let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
                let file = dir.root.join("queue.sqlite");
                let uri = format!("sqlite://{}?mode=rwc", file.display());
                (uri, Box::new(dir))
            }
            #[cfg(feature = "postgres")]
            Kind::Postgres => {
                let (uri, server) = crate::tests_cfg::postgres::setup_postgres_database().await;
                (uri, Box::new(server))
            }
            #[cfg(feature = "redis")]
            Kind::Redis => {
                let (uri, server) = crate::tests_cfg::redis::setup_redis_container().await;
                (uri, Box::new(server))
            }
        };
        Self {
            kind,
            uri,
            stop: Duration::from_secs(5),
            _keep: keep,
        }
    }

    async fn queue(&self, process: &serde_json::Value) -> Queue {
        queue(self.kind, &self.uri, process, self.stop).await
    }

    /// Moves the last heartbeat of every worker process `seconds` back.
    async fn age_heartbeats(&self, seconds: i64) {
        match self.kind {
            #[cfg(feature = "sqlite")]
            Kind::Sqlite => {
                let pool = sqlx::SqlitePool::connect(&self.uri).await.unwrap();
                sqlx::query(
                    "UPDATE sqlt_loco_queue_processes SET last_heartbeat_at = \
                     strftime('%Y-%m-%d %H:%M:%f', last_heartbeat_at, '-' || $1 || ' seconds')",
                )
                .bind(seconds)
                .execute(&pool)
                .await
                .unwrap();
            }
            #[cfg(feature = "postgres")]
            Kind::Postgres => {
                let pool = sqlx::PgPool::connect(&self.uri).await.unwrap();
                sqlx::query(
                    "UPDATE pg_loco_queue_processes SET last_heartbeat_at = last_heartbeat_at - \
                     INTERVAL '1 second' * $1",
                )
                .bind(i32::try_from(seconds).unwrap())
                .execute(&pool)
                .await
                .unwrap();
            }
            #[cfg(feature = "redis")]
            Kind::Redis => super::redis::tests::age_heartbeats(&self.uri, seconds).await,
        }
    }

    /// How many jobs a worker or `jobs requeue` of 1.x would touch, by the
    /// values it looks for.
    async fn seen_by_1_x(&self) -> usize {
        let count: i64 = match self.kind {
            #[cfg(feature = "sqlite")]
            Kind::Sqlite => {
                let pool = sqlx::SqlitePool::connect(&self.uri).await.unwrap();
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM sqlt_loco_queue WHERE status IN ('queued', \
                     'processing')",
                )
                .fetch_one(&pool)
                .await
                .unwrap()
            }
            #[cfg(feature = "postgres")]
            Kind::Postgres => {
                let pool = sqlx::PgPool::connect(&self.uri).await.unwrap();
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM pg_loco_queue WHERE status IN ('queued', 'processing')",
                )
                .fetch_one(&pool)
                .await
                .unwrap()
            }
            #[cfg(feature = "redis")]
            Kind::Redis => {
                i64::try_from(super::redis::tests::seen_by_1_x(&self.uri).await).unwrap()
            }
        };
        usize::try_from(count).unwrap()
    }

    /// Adds a job as 1.x stores it, an hour old, held by a worker when `held`.
    #[cfg_attr(not(loco_db), allow(unused_variables))]
    async fn add_as_1_x(&self, id: &str, held: bool, unique_key: Option<&str>) {
        let status = if held { "processing" } else { "queued" };
        match self.kind {
            #[cfg(feature = "sqlite")]
            Kind::Sqlite => {
                let pool = sqlx::SqlitePool::connect(&self.uri).await.unwrap();
                sqlx::query(
                    "INSERT INTO sqlt_loco_queue (id, name, task_data, status, run_at, \
                     updated_at, unique_key) VALUES ($1, 'Job', '{\"n\":1}', $2, DATETIME('now', \
                     '-1 hour'), DATETIME('now', '-1 hour'), $3)",
                )
                .bind(id)
                .bind(status)
                .bind(unique_key)
                .execute(&pool)
                .await
                .unwrap();
            }
            #[cfg(feature = "postgres")]
            Kind::Postgres => {
                let pool = sqlx::PgPool::connect(&self.uri).await.unwrap();
                sqlx::query(
                    "INSERT INTO pg_loco_queue (id, name, task_data, status, run_at, updated_at, \
                     unique_key) VALUES ($1, 'Job', '{\"n\":1}', $2, NOW() - INTERVAL '1 hour', \
                     NOW() - INTERVAL '1 hour', $3)",
                )
                .bind(id)
                .bind(status)
                .bind(unique_key)
                .execute(&pool)
                .await
                .unwrap();
            }
            #[cfg(feature = "redis")]
            Kind::Redis => super::redis::tests::add_as_1_x(&self.uri, id, held).await,
        }
    }
}

/// Settings under which a dead worker is noticed after two seconds.
fn fast(max_recoveries: u32) -> serde_json::Value {
    json!({
        "heartbeat_interval_seconds": 1,
        "alive_threshold_seconds": 3,
        "max_recoveries": max_recoveries,
    })
}

async fn enqueue(queue: &Queue, name: &str) -> String {
    queue
        .enqueue(name.to_string(), None, json!({}), None, None)
        .await
        .unwrap()
        .unwrap()
}

async fn job(queue: &Queue, id: &str) -> Job {
    let jobs = queue.get_jobs(None, None).await.unwrap();
    jobs.into_iter().find(|job| job.id == id).expect("the job")
}

async fn until(what: &str, mut done: impl AsyncFnMut() -> bool) {
    let start = Instant::now();
    while !done().await {
        assert!(
            start.elapsed() < PATIENCE,
            "{what}: not within {PATIENCE:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Counts its runs in `runs` and then does what `body` does.
fn handler<F: std::future::Future<Output = Result<()>> + Send + 'static>(
    runs: &Arc<AtomicUsize>,
    body: impl Fn() -> F + Send + Sync + 'static,
) -> JobHandler {
    let runs = runs.clone();
    Box::new(move |_id, _data| {
        runs.fetch_add(1, Ordering::SeqCst);
        Box::pin(body())
    })
}

/// A worker of its own runtime and connections, so it can be killed.
struct Victim(Option<tokio::runtime::Runtime>);

impl Victim {
    /// Starts a worker whose job never ends, and waits for it to have one.
    async fn start(backend: &Backend, process: serde_json::Value) -> Self {
        let runs = Arc::new(AtomicUsize::new(0));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (kind, uri, stop) = (backend.kind, backend.uri.clone(), backend.stop);
        let handler = handler(&runs, std::future::pending);
        runtime.spawn(async move {
            let queue = queue(kind, &uri, &process, stop).await;
            queue
                .0
                .register_handler("Job".to_string(), handler)
                .await
                .unwrap();
            queue.run(vec![]).await.unwrap();
        });
        until("the worker takes the job", async || {
            runs.load(Ordering::SeqCst) == 1
        })
        .await;
        Self(Some(runtime))
    }

    /// Ends the worker with nothing written, as `kill -9` does.
    fn kill(mut self) {
        self.0.take().unwrap().shutdown_background();
    }
}

struct Worker {
    queue: Arc<Queue>,
    run: tokio::task::JoinHandle<Result<()>>,
}

impl Worker {
    async fn start(backend: &Backend, process: &serde_json::Value, handler: JobHandler) -> Self {
        let queue = Arc::new(backend.queue(process).await);
        queue
            .0
            .register_handler("Job".to_string(), handler)
            .await
            .unwrap();
        let running = queue.clone();
        Self {
            queue,
            run: tokio::spawn(async move { running.run(vec![]).await }),
        }
    }

    /// Stops the worker; how long that took.
    async fn stop(self) -> Duration {
        let start = Instant::now();
        self.queue.shutdown().unwrap();
        tokio::time::timeout(PATIENCE, self.run)
            .await
            .expect("the worker stops")
            .unwrap()
            .unwrap();
        start.elapsed()
    }
}

/// Runs `test` on every backend at the same time.
fn on_each<F: std::future::Future<Output = ()>>(test: impl Fn(Backend) -> F + Sync) {
    std::thread::scope(|scope| {
        for &kind in KINDS {
            let test = &test;
            std::thread::Builder::new()
                .name(format!("{kind:?}"))
                .spawn_scoped(scope, move || {
                    let runtime = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(3)
                        .enable_all()
                        .build()
                        .unwrap();
                    runtime.block_on(async { test(Backend::new(kind).await).await });
                })
                .unwrap();
        }
    });
}

#[test]
fn a_worker_without_settings_recovers_the_job_of_a_killed_one() {
    on_each(|backend| async move {
        let none = serde_json::Value::Null;
        let queue = backend.queue(&none).await;
        let id = enqueue(&queue, "Job").await;
        Victim::start(&backend, none.clone()).await.kill();
        assert_eq!(job(&queue, &id).await.status, JobStatus::Processing);

        backend.age_heartbeats(301).await;
        let runs = Arc::new(AtomicUsize::new(0));
        let worker = Worker::start(&backend, &none, handler(&runs, || async { Ok(()) })).await;
        until("the job runs again", async || {
            job(&queue, &id).await.status == JobStatus::Completed
        })
        .await;
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        worker.stop().await;
    });
}

#[test]
fn a_job_of_a_silent_worker_is_left_alone_until_the_threshold() {
    on_each(|backend| async move {
        let none = serde_json::Value::Null;
        let queue = backend.queue(&none).await;
        let id = enqueue(&queue, "Job").await;
        Victim::start(&backend, none.clone()).await.kill();

        backend.age_heartbeats(240).await;
        let runs = Arc::new(AtomicUsize::new(0));
        let worker = Worker::start(&backend, &none, handler(&runs, || async { Ok(()) })).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        assert_eq!(job(&queue, &id).await.status, JobStatus::Processing);
        worker.stop().await;
    });
}

#[test]
fn a_long_job_of_a_live_worker_is_not_taken_over() {
    on_each(|backend| async move {
        let queue = backend.queue(&fast(3)).await;
        let runs = Arc::new(AtomicUsize::new(0));
        // It blocks its thread for longer than the threshold, which must not
        // hold up the heartbeat.
        let long = || async {
            std::thread::sleep(Duration::from_secs(7));
            Ok(())
        };
        let first = Worker::start(&backend, &fast(3), handler(&runs, long)).await;
        let second = Worker::start(&backend, &fast(3), handler(&runs, long)).await;
        let id = enqueue(&queue, "Job").await;
        until("the job ends", async || {
            job(&queue, &id).await.status == JobStatus::Completed
        })
        .await;
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        first.stop().await;
        second.stop().await;
    });
}

#[test]
fn a_job_that_keeps_killing_its_worker_fails() {
    on_each(|backend| async move {
        let queue = backend.queue(&fast(1)).await;
        let id = enqueue(&queue, "Job").await;
        // The second worker recovers the job of the first and dies of it too.
        for _ in 0..2 {
            Victim::start(&backend, fast(1)).await.kill();
        }
        let runs = Arc::new(AtomicUsize::new(0));
        let worker = Worker::start(&backend, &fast(1), handler(&runs, || async { Ok(()) })).await;
        until("the job fails", async || {
            job(&queue, &id).await.status == JobStatus::Failed
        })
        .await;
        let failed = job(&queue, &id).await;
        let error = failed.error_message.unwrap_or_default();
        assert!(error.contains("died 2 times in a row"), "{error}");
        assert_eq!(runs.load(Ordering::SeqCst), 0);
        worker.stop().await;
    });
}

#[test]
fn a_worker_that_stops_returns_unfinished_jobs_after_the_timeout() {
    on_each(|mut backend| async move {
        backend.stop = Duration::from_secs(2);
        let settings = fast(0);
        let queue = backend.queue(&settings).await;
        let id = enqueue(&queue, "Job").await;
        let runs = Arc::new(AtomicUsize::new(0));
        let hangs = handler(&runs, std::future::pending);
        let worker = Worker::start(&backend, &settings, hangs).await;
        until("the job starts", async || runs.load(Ordering::SeqCst) == 1).await;
        let took = worker.stop().await;
        assert!(took >= Duration::from_secs(2), "{took:?}");
        assert!(took < Duration::from_secs(10), "{took:?}");
        assert_eq!(job(&queue, &id).await.status, JobStatus::Queued);

        // It is not counted as a crash: `max_recoveries` is 0 here.
        let worker = Worker::start(&backend, &settings, handler(&runs, || async { Ok(()) })).await;
        until("the job runs again", async || {
            job(&queue, &id).await.status == JobStatus::Completed
        })
        .await;
        worker.stop().await;
    });
}

#[test]
fn a_worker_that_stops_lets_a_short_job_finish() {
    on_each(|backend| async move {
        let queue = backend.queue(&serde_json::Value::Null).await;
        let id = enqueue(&queue, "Job").await;
        let runs = Arc::new(AtomicUsize::new(0));
        let short = handler(&runs, || async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            Ok(())
        });
        let worker = Worker::start(&backend, &serde_json::Value::Null, short).await;
        until("the job starts", async || runs.load(Ordering::SeqCst) == 1).await;
        let took = worker.stop().await;
        assert!(took < Duration::from_secs(4), "{took:?}");
        assert_eq!(job(&queue, &id).await.status, JobStatus::Completed);
    });
}

#[test]
fn a_delayed_job_never_starts_early() {
    on_each(|backend| async move {
        let queue = backend.queue(&serde_json::Value::Null).await;
        let starts = Arc::new(Mutex::new(Vec::<(DateTime<Utc>, DateTime<Utc>)>::new()));
        let seen = starts.clone();
        let handler: JobHandler = Box::new(move |_id, data| {
            let due = serde_json::from_value(data["due"].clone()).unwrap();
            seen.lock().unwrap().push((due, Utc::now()));
            Box::pin(async { Ok(()) })
        });
        let start = Utc::now();
        for n in 0..40 {
            let due = start + chrono::Duration::milliseconds(500 + n * 97);
            queue
                .enqueue_at(
                    "Job".to_string(),
                    None,
                    json!({ "due": due }),
                    None,
                    None,
                    due,
                )
                .await
                .unwrap();
        }
        let worker = Worker::start(&backend, &serde_json::Value::Null, handler).await;
        until("every job runs", async || {
            starts.lock().unwrap().len() == 40
        })
        .await;
        for (due, started) in starts.lock().unwrap().iter() {
            assert!(started >= due, "{} early", *due - *started);
        }
        worker.stop().await;
    });
}

#[test]
fn many_processes_can_set_up_one_storage_together() {
    for _ in 0..3 {
        on_each(|backend| async move {
            // Each has its own connections, as a process of its own does.
            let mut queues = Vec::new();
            for _ in 0..12 {
                queues.push(backend.queue(&serde_json::Value::Null).await);
            }
            let start = Arc::new(tokio::sync::Barrier::new(queues.len()));
            let setups: Vec<_> = queues
                .into_iter()
                .map(|queue| {
                    let start = start.clone();
                    tokio::spawn(async move {
                        start.wait().await;
                        queue.setup().await
                    })
                })
                .collect();
            for setup in setups {
                setup.await.unwrap().unwrap();
            }
        });
    }
}

#[test]
fn a_job_can_be_queued_before_a_worker_ever_ran() {
    for form in 0..4 {
        on_each(|backend| async move {
            let queue = backend.queue(&serde_json::Value::Null).await;
            let name = || "Job".to_string();
            match form {
                0 => drop(
                    queue
                        .enqueue(name(), None, json!({}), None, None)
                        .await
                        .unwrap(),
                ),
                1 => {
                    let at = Utc::now() + chrono::Duration::minutes(1);
                    let queued = queue.enqueue_at(name(), None, json!({}), None, None, at);
                    queued.await.unwrap();
                }
                2 => {
                    let jobs = vec![(json!({}), None)];
                    queue.enqueue_batch(name(), None, jobs, None).await.unwrap();
                }
                _ => {
                    let key = "once".to_string();
                    let queued = queue.enqueue_unique(name(), None, json!({}), None, None, key);
                    let queued = queued.await;
                    // Redis has no unique jobs.
                    if queued.is_err() && queue.describe() == "redis queue" {
                        return;
                    }
                    queued.unwrap();
                }
            }
            assert_eq!(queue.get_jobs(None, None).await.unwrap().len(), 1);
        });
    }
}

#[test]
fn a_worker_of_1_x_finds_no_job_of_this_version() {
    on_each(|backend| async move {
        let none = serde_json::Value::Null;
        let queue = backend.queue(&none).await;
        let name = || "Job".to_string();
        let first = enqueue(&queue, "Job").await;
        assert_eq!(backend.seen_by_1_x().await, 0, "enqueue");

        Victim::start(&backend, none.clone()).await.kill();
        assert_eq!(job(&queue, &first).await.status, JobStatus::Processing);
        assert_eq!(backend.seen_by_1_x().await, 0, "a running job");
        queue.requeue(&0).await.unwrap();
        assert_eq!(job(&queue, &first).await.status, JobStatus::Queued);
        assert_eq!(backend.seen_by_1_x().await, 0, "requeue");

        let later = Utc::now() + chrono::Duration::hours(1);
        let queued = queue.enqueue_at(name(), None, json!({}), None, None, later);
        queued.await.unwrap();
        let jobs = vec![(json!({}), None), (json!({}), Some(1))];
        queue.enqueue_batch(name(), None, jobs, None).await.unwrap();
        let mut deferred = super::NewJob::new("Job", json!({}));
        deferred.id = Some(deferred.id_or_new());
        queue.0.enqueue_deferred(vec![deferred]).await.unwrap();
        let mut expected = 5;
        if queue.describe() != "redis queue" {
            let key = "once".to_string();
            let queued = queue.enqueue_unique(name(), None, json!({}), None, None, key);
            queued.await.unwrap();
            expected += 1;
        }
        let all = queue
            .get_jobs(Some(&vec![JobStatus::Queued]), None)
            .await
            .unwrap();
        assert_eq!(all.len(), expected);
        assert_eq!(backend.seen_by_1_x().await, 0, "the other ways to queue");

        // A failed job is retried, and a job is given back by a stopping worker.
        let runs = Arc::new(AtomicUsize::new(0));
        let fails = || async { Err(crate::Error::string("no")) };
        let worker = Worker::start(&backend, &none, handler(&runs, fails)).await;
        until("a job fails", async || {
            let failed = queue.get_jobs(Some(&vec![JobStatus::Failed]), None).await;
            !failed.unwrap().is_empty()
        })
        .await;
        worker.stop().await;
        assert!(queue.retry_failed(None).await.unwrap() > 0);
        assert_eq!(backend.seen_by_1_x().await, 0, "retry");
    });
}

#[test]
fn jobs_of_1_x_run_and_are_listed_cancelled_and_cleared() {
    on_each(|backend| async move {
        let none = serde_json::Value::Null;
        let queue = backend.queue(&none).await;
        queue.setup().await.unwrap();
        backend.add_as_1_x("waiting", false, None).await;
        backend.add_as_1_x("held", true, None).await;
        assert_eq!(backend.seen_by_1_x().await, 2);
        assert_eq!(job(&queue, "waiting").await.status, JobStatus::Queued);
        assert_eq!(job(&queue, "held").await.status, JobStatus::Processing);
        let held = queue.get_job("held").await.unwrap().unwrap();
        assert_eq!(held.status, JobStatus::Processing);

        queue.requeue(&30).await.unwrap();
        assert_eq!(job(&queue, "held").await.status, JobStatus::Queued);
        let runs = Arc::new(AtomicUsize::new(0));
        let worker = Worker::start(&backend, &none, handler(&runs, || async { Ok(()) })).await;
        until("both jobs run", async || {
            job(&queue, "waiting").await.status == JobStatus::Completed
                && job(&queue, "held").await.status == JobStatus::Completed
        })
        .await;
        worker.stop().await;
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        assert_eq!(backend.seen_by_1_x().await, 0);

        backend.add_as_1_x("cancelled", false, None).await;
        queue.cancel_jobs("Job").await.unwrap();
        assert_eq!(job(&queue, "cancelled").await.status, JobStatus::Cancelled);

        backend.add_as_1_x("queued", false, None).await;
        backend.add_as_1_x("processing", true, None).await;
        let unfinished = vec![JobStatus::Queued, JobStatus::Processing];
        queue.clear_by_status(unfinished.clone()).await.unwrap();
        let left = queue.get_jobs(Some(&unfinished), None).await.unwrap();
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(backend.seen_by_1_x().await, 0);
    });
}

#[test]
fn a_unique_job_that_1_x_queued_is_not_queued_again() {
    on_each(|backend| async move {
        let queue = backend.queue(&serde_json::Value::Null).await;
        if queue.describe() == "redis queue" {
            return;
        }
        queue.setup().await.unwrap();
        backend.add_as_1_x("theirs", false, Some("once")).await;
        let once = || Some("once".to_string());
        let id = queue
            .enqueue_unique("Job".into(), None, json!({}), None, None, once().unwrap())
            .await
            .unwrap();
        assert_eq!(id.as_deref(), Some("theirs"));

        let mut deferred = super::NewJob::new("Job", json!({}));
        deferred.id = Some(deferred.id_or_new());
        deferred.unique_key = once();
        queue.0.enqueue_deferred(vec![deferred]).await.unwrap();
        assert_eq!(queue.get_jobs(None, None).await.unwrap().len(), 1);
    });
}

/// Runs `test` on every backend at the same time, each on one thread, whose log
/// a test can capture.
fn on_each_thread<F: std::future::Future<Output = ()>>(test: impl Fn(Backend) -> F + Sync) {
    std::thread::scope(|scope| {
        for &kind in KINDS {
            let test = &test;
            std::thread::Builder::new()
                .name(format!("{kind:?}"))
                .spawn_scoped(scope, move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    runtime.block_on(async { test(Backend::new(kind).await).await });
                })
                .unwrap();
        }
    });
}

#[test]
fn every_failed_run_is_logged_and_reported_once() {
    use super::execution::tests::{fail_later, FailingJob, Seen, FAILURES};

    on_each_thread(|backend| async move {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = crate::config::WorkerMode::BackgroundQueue;
        let (seen, _guard) = Seen::by(&mut ctx);
        let queue = Arc::new(backend.queue(&serde_json::Value::Null).await);
        ctx.queue_provider = Some(queue.clone());
        queue.scope_jobs_to(&ctx);
        queue.register_job::<FailingJob>(&ctx).await.unwrap();
        let retry = super::RetryPolicy {
            max_retries: 1,
            backoff: Duration::ZERO,
        };
        let retried = queue
            .0
            .set_retry_policy("FailingJob".to_string(), retry)
            .await
            .is_ok();
        let attempts = if retried { 2 } else { 1 };

        let mut ids = Vec::new();
        for (how, error) in FAILURES {
            ids.push((fail_later(&ctx, how).await.unwrap(), error));
        }
        let unknown = enqueue(&queue, "UnknownJob").await;
        let running = queue.clone();
        let run = tokio::spawn(async move { running.run(vec![]).await });
        until("the jobs fail", async || {
            let mut failed = true;
            for id in ids.iter().map(|(id, _)| id).chain([&unknown]) {
                failed &= job(&queue, id).await.status == JobStatus::Failed;
            }
            failed
        })
        .await;
        queue.shutdown().unwrap();
        run.await.unwrap().unwrap();

        for (id, error) in ids {
            for attempt in 1..=attempts {
                seen.assert_failed_once("FailingJob", &id, attempt, error);
            }
        }
        let count = 2 * attempts as usize + 1;
        assert_eq!(seen.errors().len(), count, "{:?}", seen.errors());
        assert_eq!(seen.reports().len(), count, "{:?}", seen.reports());
        let mut reports = seen.reports();
        reports.retain(|report| report.context["job"] == "UnknownJob");
        assert_eq!(reports.len(), 1);
    });
}

/// A worker that found nothing looked again a poll interval later.
#[test]
fn a_job_queued_beside_an_idle_worker_starts_at_once() {
    on_each(|backend| async move {
        let runs = Arc::new(AtomicUsize::new(0));
        let quick = handler(&runs, || async { Ok(()) });
        let worker = Worker::start(&backend, &json!(null), quick).await;
        enqueue(&worker.queue, "Job").await;
        until("the worker runs", async || runs.load(Ordering::SeqCst) == 1).await;

        let started = Instant::now();
        for run in 2..=8 {
            // Long enough to find nothing and wait.
            tokio::time::sleep(Duration::from_millis(50)).await;
            enqueue(&worker.queue, "Job").await;
            while runs.load(Ordering::SeqCst) < run {
                assert!(started.elapsed() < PATIENCE);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
        // Polling every second takes seven.
        let took = started.elapsed();
        assert!(
            took < Duration::from_secs(4),
            "{:?}: {took:?}",
            backend.kind
        );
        worker.stop().await;
    });
}
