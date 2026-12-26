//! Queueing a job inside a database transaction.
//!
//! A job queued inside a transaction must not run before the commit, and must
//! not run at all when the transaction rolls back. When the queue's tables are
//! in the transaction's database, the job is a row written by that transaction.
//! Otherwise it is queued once the transaction has committed, as Rails'
//! `enqueue_after_transaction_commit` does.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use loco_orm::{
    exec::{Current, Deferred, Executor as _},
    raw, Dialect,
};

use super::{JobId, NewJob, QueueProvider};
use crate::Result;

/// The transaction statements run in now, if one is open.
pub(super) fn current() -> Option<Current> {
    Current::__peek().filter(Current::__in_transaction)
}

/// Whether [`after_commit`] would wait: a transaction is open, and not only the
/// one a test runs in.
pub fn defers() -> bool {
    Current::__peek().is_some_and(|current| current.__defers_enqueues())
}

/// Work that waits for the commit of the transaction it was asked for in.
pub type Work = Box<dyn FnOnce() -> BoxFuture<'static, Result<()>> + Send>;

/// Runs `work` once the open transaction has committed, and drops it when the
/// transaction rolls back. With none open, gives `work` back.
///
/// # Errors
/// When the transaction refuses the callback.
pub fn after_commit(work: Work) -> Result<Option<Work>> {
    let Some(current) = current().filter(Current::__defers_enqueues) else {
        return Ok(Some(work));
    };
    current.__defer(Deferred::enqueue(move |_op, _db| {
        Box::pin(async move {
            // A transaction on another database can still be open around the
            // one that just committed.
            let done = match after_commit(work) {
                Ok(Some(work)) => work().await,
                Ok(None) => Ok(()),
                Err(err) => Err(err),
            };
            done.map_err(into_orm)
        })
    }))?;
    Ok(None)
}

/// `err` as the error of the commit it follows.
fn into_orm(err: crate::Error) -> loco_orm::Error {
    match err {
        crate::Error::Orm(err) => *err,
        err => loco_orm::Error::Configuration(format!(
            "the transaction committed, but a job queued in it failed: {err}"
        )),
    }
}

/// The ids of queued jobs, in order; `None` for one that is not known yet.
type Ids = Vec<Option<JobId>>;

/// Queues `jobs` in the open transaction `tx`, or after its commit. Gives them
/// back when they are to be queued now: straight in the transaction a test
/// runs in, on a queue that is somewhere else.
///
/// # Errors
/// When a job cannot be queued.
pub(super) async fn submit(
    provider: &Arc<dyn QueueProvider>,
    tx: &Current,
    mut jobs: Vec<NewJob>,
) -> Result<std::result::Result<Ids, Vec<NewJob>>> {
    let due = jobs.iter().filter(|job| job.is_due()).count();
    if !tx.__refuses_writes()
        && let Some(ids) = provider.enqueue_in(tx, &jobs).await?
    {
        // No worker sees the jobs before the commit.
        if due > 0 {
            let provider = provider.clone();
            // One call queues them all, with the same tags.
            let tags = jobs.into_iter().next().and_then(|job| job.tags);
            let added: Work = Box::new(move || {
                provider.jobs_added(due, tags.as_deref());
                Box::pin(async { Ok(()) })
            });
            if let Some(added) = after_commit(added)? {
                added().await?;
            }
        }
        return Ok(Ok(ids.into_iter().map(Some).collect()));
    }
    if !tx.__defers_enqueues() {
        return Ok(Err(jobs));
    }
    for job in &mut jobs {
        provider.prepare(job)?;
    }
    let ids = jobs.iter().map(|job| job.id.clone()).collect();
    let provider = provider.clone();
    let queue: Work = Box::new(move || {
        Box::pin(async move {
            let tags = jobs.first().and_then(|job| job.tags.clone());
            provider.enqueue_deferred(jobs).await?;
            provider.jobs_added(due, tags.as_deref());
            Ok(())
        })
    });
    if let Some(queue) = after_commit(queue)? {
        queue().await?;
    }
    Ok(Ok(ids))
}

/// How many jobs one `INSERT` takes.
const CHUNK: usize = 1_000;

/// Writes `jobs` to the queue table `table` in the transaction `tx`.
/// `unique_queued` is the predicate of the index behind unique jobs, and
/// `timestamp` writes a time as the table stores it.
pub(super) async fn insert(
    tx: &Current,
    table: &str,
    unique_queued: &str,
    timestamp: fn(chrono::DateTime<chrono::Utc>) -> String,
    jobs: &[NewJob],
) -> std::result::Result<Vec<JobId>, loco_orm::Error> {
    let row = match tx.dialect() {
        Dialect::Postgres => {
            "(?, CAST(CAST(? AS text) AS jsonb), ?, CAST(CAST(? AS text) AS timestamptz), \
             CAST(CAST(? AS text) AS jsonb), ?, ?, 'ready')"
        }
        _ => "(?, ?, ?, ?, ?, ?, ?, 'ready')",
    };
    let into = format!(
        "INSERT INTO {table} (id, task_data, name, run_at, tags, priority, unique_key, status) \
         VALUES "
    );
    let mut ids = Vec::with_capacity(jobs.len());
    let (unique, plain): (Vec<_>, Vec<_>) = jobs.iter().partition(|job| job.unique_key.is_some());

    for chunk in plain.chunks(CHUNK) {
        let mut insert = raw::execute(&format!("{into}{}", vec![row; chunk.len()].join(", ")))
            .portable()
            .named("Enqueue");
        for job in chunk {
            let id = job.id_or_new();
            insert = bind(insert, job, &id, timestamp);
            ids.push(id);
        }
        insert.run().on(tx).await?;
    }

    for job in unique {
        ids.push(
            insert_unique(
                tx,
                table,
                &format!(
                    "{into}{row} ON CONFLICT (name, unique_key) WHERE {unique_queued} DO NOTHING"
                ),
                timestamp,
                job,
            )
            .await?,
        );
    }
    Ok(ids)
}

/// One unique job: its id, or that of the job already queued under its key.
async fn insert_unique(
    tx: &Current,
    table: &str,
    sql: &str,
    timestamp: fn(chrono::DateTime<chrono::Utc>) -> String,
    job: &NewJob,
) -> std::result::Result<JobId, loco_orm::Error> {
    let key = job.unique_key.clone().unwrap_or_default();
    // The unique index covers the jobs this version queues; those of 1.x are
    // found by the lookup alone. Another process can queue the job after the
    // lookup, and a worker can take it before the next one.
    for _ in 0..3 {
        let queued = raw::query::<(String,)>(&format!(
            "SELECT id FROM {table} WHERE name = ? AND unique_key = ? AND status IN ('queued', \
             'ready') LIMIT 1"
        ))
        .portable()
        .bind(job.class.clone())
        .bind(key.clone())
        .first()
        .on(tx)
        .await?;
        if let Some((id,)) = queued {
            return Ok(id);
        }
        let id = job.id_or_new();
        let insert = bind(
            raw::execute(sql).portable().named("Enqueue"),
            job,
            &id,
            timestamp,
        );
        if insert.run().on(tx).await? > 0 {
            return Ok(id);
        }
    }
    Err(loco_orm::Error::Configuration(format!(
        "could not enqueue unique job `{}` with key `{key}`",
        job.class
    )))
}

/// Binds the row of `job`, in the order of the columns above.
fn bind(
    insert: raw::RawExecute,
    job: &NewJob,
    id: &str,
    timestamp: fn(chrono::DateTime<chrono::Utc>) -> String,
) -> raw::RawExecute {
    let text = |insert: raw::RawExecute, value: Option<String>| match value {
        Some(value) => insert.bind(value),
        None => insert.bind_null::<String>(),
    };
    let tags = job.tags.as_ref().map(|tags| serde_json::json!(tags));
    let insert = insert
        .bind(id.to_string())
        .bind(job.args.to_string())
        .bind(job.class.clone())
        .bind(timestamp(job.run_at.unwrap_or_else(chrono::Utc::now)));
    let insert = text(insert, tags.map(|tags| tags.to_string())).bind(job.priority.unwrap_or(0));
    text(insert, job.unique_key.clone())
}

/// The app's pools already compared with the queue's database, and whether they
/// are on it.
#[derive(Default)]
pub(super) struct SameDatabase(std::sync::Mutex<Vec<(Pool, bool)>>);

/// The pool behind a transaction, by identity.
type Pool = std::sync::Weak<dyn std::any::Any + Send + Sync>;

impl SameDatabase {
    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<(Pool, bool)>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The answer for the pool behind `tx`, when there is one.
    pub(super) fn known(&self, tx: &Current) -> Option<bool> {
        let pool = tx.__pool_key()?;
        self.entries()
            .iter()
            .find(|(known, _)| known.ptr_eq(&pool))
            .map(|(_, same)| *same)
    }

    /// Keeps the answer for the pool behind `tx`.
    pub(super) fn remember(&self, tx: &Current, same: bool) {
        let Some(pool) = tx.__pool_key() else { return };
        let mut entries = self.entries();
        entries.retain(|(known, _)| known.strong_count() > 0 && !known.ptr_eq(&pool));
        entries.push((pool, same));
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod tests {
    use std::time::Duration;

    use loco_orm::Db;

    use super::*;
    use crate::{
        app::AppContext,
        bgworker::{sqlt, Job, Queue},
        config::{SqliteQueueConfig, WorkerMode},
        controller::Json,
        jobs::Job as _,
        tests_cfg,
    };

    struct Note;
    impl crate::jobs::Job for Note {
        type Args = Json<String>;
        async fn perform(_ctx: &AppContext, _args: Self::Args) -> Result<()> {
            Ok(())
        }
    }

    /// An app and its queue; `inside` when both are in the same database.
    struct App {
        name: &'static str,
        ctx: AppContext,
        inside: bool,
        _keep: Vec<Box<dyn std::any::Any>>,
    }

    impl App {
        async fn new(
            name: &'static str,
            url: &str,
            queue: Queue,
            inside: bool,
            keep: Vec<Box<dyn std::any::Any>>,
        ) -> Self {
            let mut ctx = tests_cfg::app::get_app_context().await;
            ctx.db = Db::connect(url).await.unwrap();
            ctx.config.workers.mode = WorkerMode::BackgroundQueue;
            ctx.queue_provider = Some(Arc::new(queue));
            raw::execute("CREATE TABLE notes (body VARCHAR(50))")
                .run()
                .on(&ctx.db)
                .await
                .unwrap();
            Self {
                name,
                ctx,
                inside,
                _keep: keep,
            }
        }

        /// What the queue holds, as another connection sees it.
        async fn queued(&self) -> Vec<Job> {
            let queue = self.ctx.queue_provider.as_ref().unwrap();
            match queue.get_jobs(None, None).await {
                Ok(jobs) => jobs,
                // The first job creates the tables, in its own transaction.
                Err(err) if err.to_string().contains("no such table") => Vec::new(),
                Err(err) => panic!("{}: {err}", self.name),
            }
        }

        async fn count(&self) -> usize {
            self.queued().await.len()
        }

        async fn notes(&self) -> i64 {
            raw::query::<(i64,)>("SELECT COUNT(*) FROM notes")
                .one()
                .on(&self.ctx.db)
                .await
                .unwrap()
                .0
        }

        async fn clear(&self) {
            let queue = self.ctx.queue_provider.as_ref().unwrap();
            queue.clear().await.unwrap();
            raw::execute("DELETE FROM notes")
                .run()
                .on(&self.ctx.db)
                .await
                .unwrap();
        }
    }

    fn folder() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default().drop(true).create().unwrap()
    }

    fn sqlite_url(folder: &tree_fs::Tree, file: &str) -> String {
        format!("sqlite://{}?mode=rwc", folder.root.join(file).display())
    }

    async fn sqlite_queue(url: &str) -> Queue {
        let config: SqliteQueueConfig =
            serde_json::from_value(serde_json::json!({ "uri": url })).unwrap();
        // No `setup`: the queue creates its tables when the first job arrives.
        sqlt::create_provider(&config, std::time::Duration::from_secs(5))
            .await
            .unwrap()
    }

    /// Every pairing of an app database and a queue this build has.
    async fn apps() -> Vec<App> {
        let mut apps = Vec::new();
        let dir = folder();
        let url = sqlite_url(&dir, "app.sqlite");
        let queue = sqlite_queue(&url).await;
        apps.push(App::new("SQLite, same file", &url, queue, true, vec![Box::new(dir)]).await);

        let dir = folder();
        let url = sqlite_url(&dir, "app.sqlite");
        let queue = sqlite_queue(&sqlite_url(&dir, "queue.sqlite")).await;
        apps.push(
            App::new(
                "SQLite, another file",
                &url,
                queue,
                false,
                vec![Box::new(dir)],
            )
            .await,
        );

        #[cfg(feature = "postgres")]
        {
            use crate::{bgworker::pg, tests_cfg::postgres::setup_postgres_database};
            async fn queue(url: &str) -> Queue {
                let config = serde_json::from_value(serde_json::json!({ "uri": url })).unwrap();
                pg::create_provider(&config, std::time::Duration::from_secs(5))
                    .await
                    .unwrap()
            }
            let (url, server) = setup_postgres_database().await;
            let same = queue(&url).await;
            apps.push(App::new("PostgreSQL, same", &url, same, true, vec![Box::new(server)]).await);
            let (url, server) = setup_postgres_database().await;
            let (other, other_server) = setup_postgres_database().await;
            let elsewhere = queue(&other).await;
            let keep: Vec<Box<dyn std::any::Any>> = vec![Box::new(server), Box::new(other_server)];
            apps.push(App::new("PostgreSQL, another", &url, elsewhere, false, keep).await);
        }
        #[cfg(feature = "redis")]
        {
            let (redis, server) = tests_cfg::redis::setup_redis_container().await;
            let config = serde_json::from_value(serde_json::json!({ "uri": redis })).unwrap();
            let queue =
                crate::bgworker::redis::create_provider(&config, std::time::Duration::from_secs(5))
                    .await
                    .unwrap();
            let dir = folder();
            let url = sqlite_url(&dir, "app.sqlite");
            let keep: Vec<Box<dyn std::any::Any>> = vec![Box::new(dir), Box::new(server)];
            apps.push(App::new("SQLite and Redis", &url, queue, false, keep).await);
        }
        apps
    }

    async fn write() -> loco_orm::Result<()> {
        raw::execute("INSERT INTO notes (body) VALUES ('x')")
            .run()
            .await
            .map(|_| ())
    }

    async fn later(ctx: &AppContext) -> Result<String> {
        Note::perform_later(ctx, &Json("x".to_string())).await
    }

    fn stop<T>() -> Result<T> {
        Err(crate::Error::string("roll back"))
    }

    /// The three transaction forms, each ending as `commit` says.
    async fn in_form(app: &App, form: usize, commit: bool) -> Result<String> {
        let ctx = &app.ctx;
        let body = async || -> Result<String> {
            write().await?;
            let id = later(ctx).await?;
            // Nobody else sees the job before the commit.
            assert_eq!(app.count().await, 0, "{} form {form}: early", app.name);
            if commit {
                Ok(id)
            } else {
                stop()
            }
        };
        match form {
            0 => loco_orm::transaction(async |_tx| body().await).await,
            1 => ctx.db.transaction(async |_tx| body().await).await,
            _ => Current::get()?.transaction(async |_tx| body().await).await,
        }
    }

    #[tokio::test]
    async fn a_job_shares_the_fate_of_its_transaction() {
        for app in apps().await {
            let ctx = &app.ctx;
            ctx.db_scope(async || {
                for form in 0..3 {
                    assert!(in_form(&app, form, false).await.is_err());
                    assert_eq!(app.count().await, 0, "{} {form} rollback", app.name);
                    assert_eq!(app.notes().await, 0, "{} {form} rollback", app.name);

                    let id = in_form(&app, form, true).await.unwrap();
                    let jobs = app.queued().await;
                    assert_eq!(jobs.len(), 1, "{} form {form}", app.name);
                    assert_eq!(jobs[0].id, id, "{} form {form}: the id", app.name);
                    assert_eq!(app.notes().await, 1, "{} form {form}", app.name);
                    app.clear().await;
                }
            })
            .await;
        }
    }

    #[tokio::test]
    async fn bulk_delayed_and_unique_jobs_wait_for_the_commit() {
        for app in apps().await {
            let ctx = &app.ctx;
            let unique = app.name != "SQLite and Redis";
            ctx.db_scope(async || {
                for commit in [false, true] {
                    let before = chrono::Utc::now();
                    let done = loco_orm::transaction(async |_tx| -> Result<Vec<String>> {
                        write().await?;
                        let args = ["a", "b", "c"].map(|s| Json(s.to_string()));
                        let mut ids = Note::perform_all_later(ctx, &args).await?;
                        ids.push(
                            Note::set()
                                .wait(Duration::from_secs(60))
                                .perform_later(ctx, &Json("d".to_string()))
                                .await?,
                        );
                        if unique {
                            let once = Note::set().unique("once");
                            ids.push(once.perform_later(ctx, &Json("e".to_string())).await?);
                        }
                        assert_eq!(app.count().await, 0, "{}", app.name);
                        if commit {
                            Ok(ids)
                        } else {
                            stop()
                        }
                    })
                    .await;
                    let jobs = app.queued().await;
                    if !commit {
                        assert!(done.is_err() && jobs.is_empty(), "{}", app.name);
                        continue;
                    }
                    let ids = done.unwrap();
                    assert_eq!(jobs.len(), ids.len(), "{}", app.name);
                    if app.inside {
                        // A worker of 1.x would take a `queued` row.
                        let table = if app.name.starts_with("SQLite") {
                            "sqlt_loco_queue"
                        } else {
                            "pg_loco_queue"
                        };
                        let (seen,) = raw::query::<(i64,)>(&format!(
                            "SELECT COUNT(*) FROM {table} WHERE status = 'queued'"
                        ))
                        .first()
                        .await
                        .unwrap()
                        .unwrap();
                        assert_eq!(seen, 0, "{}", app.name);
                    }
                    for id in &ids {
                        assert!(jobs.iter().any(|job| &job.id == id), "{}: {id}", app.name);
                    }
                    let delayed = jobs.iter().find(|job| job.id == ids[3]).unwrap();
                    assert!(delayed.run_at >= before + chrono::Duration::seconds(60));
                    if unique {
                        // A second one with the key is not queued again.
                        let again = loco_orm::transaction(async |_tx| {
                            let once = Note::set().unique("once");
                            once.perform_later(ctx, &Json("f".to_string())).await
                        })
                        .await
                        .unwrap();
                        assert_eq!(app.count().await, ids.len(), "{}", app.name);
                        if app.inside {
                            assert_eq!(again, ids[4], "{}", app.name);
                        }
                    }
                }
            })
            .await;
        }
    }

    #[tokio::test]
    async fn a_job_of_a_savepoint_that_rolled_back_is_dropped() {
        for app in apps().await {
            let ctx = &app.ctx;
            ctx.db_scope(async || {
                let kept = ctx
                    .db
                    .transaction(async |tx| -> Result<Vec<String>> {
                        let first = later(ctx).await?;
                        let dropped: Result<()> = tx
                            .transaction(async |_sp| {
                                write().await?;
                                later(ctx).await?;
                                stop()
                            })
                            .await;
                        assert!(dropped.is_err());
                        let second = tx.transaction(async |_sp| later(ctx).await).await?;
                        assert_eq!(app.count().await, 0, "{}", app.name);
                        Ok(vec![first, second])
                    })
                    .await
                    .unwrap();
                let mut queued: Vec<_> = app.queued().await.into_iter().map(|j| j.id).collect();
                queued.sort();
                let mut kept = kept;
                kept.sort();
                assert_eq!(queued, kept, "{}", app.name);
                assert_eq!(app.notes().await, 0, "{}", app.name);

                // A released savepoint goes with its transaction.
                app.clear().await;
                let done: Result<()> = ctx
                    .db
                    .transaction(async |tx| {
                        tx.transaction(async |_sp| later(ctx).await).await?;
                        stop()
                    })
                    .await;
                assert!(done.is_err());
                assert_eq!(app.count().await, 0, "{}", app.name);
            })
            .await;
        }
    }

    #[tokio::test]
    async fn a_begin_guard_carries_the_jobs_queued_in_its_scope() {
        for app in apps().await {
            let ctx = &app.ctx;
            ctx.db_scope(async || {
                for commit in [false, true] {
                    let tx = ctx.db.begin().await.unwrap();
                    tx.scope(async {
                        write().await.unwrap();
                        later(ctx).await.unwrap();
                    })
                    .await;
                    let savepoint = tx.savepoint("nested").await.unwrap();
                    savepoint.scope(async { later(ctx).await.unwrap() }).await;
                    savepoint.rollback().await.unwrap();
                    assert_eq!(app.count().await, 0, "{}", app.name);
                    if commit {
                        tx.commit().await.unwrap();
                    } else {
                        tx.rollback().await.unwrap();
                    }
                    assert_eq!(app.count().await, usize::from(commit), "{}", app.name);
                    assert_eq!(app.notes().await, i64::from(commit), "{}", app.name);
                }
            })
            .await;
        }
    }

    /// `loco_rs::testing` runs each test in a transaction that never commits.
    #[tokio::test]
    async fn in_a_test_transaction_jobs_are_queued_as_the_code_runs() {
        for app in apps().await {
            let ctx = &app.ctx;
            let tx = ctx.db.begin().await.unwrap();
            tx.__fixture();
            tx.scope(async {
                write().await.unwrap();
                later(ctx).await.unwrap();
                let here = if app.inside { 0 } else { 1 };
                assert_eq!(app.count().await, here, "{}", app.name);

                let blocks = loco_orm::transaction(async |_tx| -> Result<()> {
                    later(ctx).await?;
                    assert_eq!(app.count().await, here, "{}", app.name);
                    Ok(())
                })
                .await;
                blocks.unwrap();
                let here = if app.inside { 0 } else { 2 };
                assert_eq!(app.count().await, here, "{}", app.name);

                let undone = loco_orm::transaction(async |_tx| -> Result<()> {
                    later(ctx).await?;
                    stop()
                })
                .await;
                assert!(undone.is_err());
                assert_eq!(app.count().await, here, "{}", app.name);
            })
            .await;
            tx.rollback().await.unwrap();
            let left = if app.inside { 0 } else { 2 };
            assert_eq!(app.count().await, left, "{}", app.name);
        }
    }

    #[cfg(feature = "mailer")]
    #[tokio::test]
    async fn a_mail_delivered_later_waits_for_the_commit() {
        let mail = || crate::mailer::MultiEmail {
            to: vec!["ann@example.com".to_string()],
            subject: "Hi".to_string(),
            text: "hello".to_string(),
            ..Default::default()
        };
        for app in apps().await {
            let ctx = &app.ctx;
            ctx.db_scope(async || {
                for commit in [false, true] {
                    let _ = loco_orm::transaction(async |_tx| -> Result<()> {
                        write().await?;
                        crate::mailer::DeliverMailJob::perform_later(ctx, &Json(mail())).await?;
                        assert_eq!(app.count().await, 0, "{}", app.name);
                        if commit {
                            Ok(())
                        } else {
                            stop()
                        }
                    })
                    .await;
                    assert_eq!(app.count().await, usize::from(commit), "{}", app.name);
                }
            })
            .await;
        }
    }

    #[tokio::test]
    async fn in_process_jobs_start_after_the_commit() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static RAN: AtomicUsize = AtomicUsize::new(0);
        struct Count;
        impl crate::jobs::Job for Count {
            type Args = Json<()>;
            async fn perform(_ctx: &AppContext, _args: Self::Args) -> Result<()> {
                RAN.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.workers.mode = WorkerMode::BackgroundAsync;
        ctx.queue_provider = None;
        ctx.db_scope(async || {
            for commit in [false, true] {
                let _ = loco_orm::transaction(async |_tx| -> Result<()> {
                    Count::perform_later(&ctx, &Json(())).await?;
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    assert_eq!(RAN.load(Ordering::SeqCst), 0);
                    if commit {
                        Ok(())
                    } else {
                        stop()
                    }
                })
                .await;
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert_eq!(RAN.load(Ordering::SeqCst), usize::from(commit));
            }
        })
        .await;
    }

    /// In the queue's own database a job goes with the transaction's connection: another one
    /// could not write before the commit.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn jobs_of_a_transaction_are_not_written_with_those_of_others() {
        let dir = folder();
        let url = sqlite_url(&dir, "app.sqlite");
        let queue = sqlite_queue(&url).await;
        let app = App::new("SQLite", &url, queue, true, vec![Box::new(dir)]).await;
        let ctx = &app.ctx;
        ctx.db_scope(async || later(ctx).await.unwrap()).await;
        app.clear().await;
        for commit in [false, true] {
            ctx.db_scope(async || {
                let mut outside = None;
                let done = loco_orm::transaction(async |_tx| -> Result<()> {
                    write().await?;
                    let theirs = ctx.clone();
                    // Waits for the lock this transaction has.
                    outside = Some(tokio::spawn(async move { later(&theirs).await }));
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    let started = std::time::Instant::now();
                    later(ctx).await?;
                    assert!(started.elapsed() < Duration::from_secs(1));
                    assert!(!outside.as_ref().unwrap().is_finished());
                    assert_eq!(app.count().await, 0);
                    if commit {
                        Ok(())
                    } else {
                        stop()
                    }
                })
                .await;
                assert_eq!(done.is_ok(), commit);
                outside.unwrap().await.unwrap().unwrap();
            })
            .await;
            // The one from outside, and that of the transaction if it is committed.
            assert_eq!(app.count().await, 1 + usize::from(commit));
            app.clear().await;
        }
    }

    /// SQLite has one writer at a time: a job queued on a second connection
    /// waited for the transaction that queued it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn sqlite_transactions_enqueue_while_a_worker_runs() {
        let dir = folder();
        let url = sqlite_url(&dir, "app.sqlite");
        let config: SqliteQueueConfig = serde_json::from_value(serde_json::json!({
            "uri": url, "num_workers": 2, "poll_interval_sec": 1,
        }))
        .unwrap();
        let queue = sqlt::create_provider(&config, std::time::Duration::from_secs(5))
            .await
            .unwrap();
        let app = App::new("SQLite", &url, queue, true, vec![Box::new(dir)]).await;
        let ctx = &app.ctx;
        let queue = ctx.queue_provider.clone().unwrap();
        queue.register_job::<Note>(ctx).await.unwrap();
        let worker = {
            let queue = queue.clone();
            tokio::spawn(async move { queue.run(vec![]).await })
        };
        ctx.db_scope(async || {
            for _ in 0..50 {
                let started = std::time::Instant::now();
                loco_orm::transaction(async |_tx| -> Result<()> {
                    write().await?;
                    later(ctx).await?;
                    write().await?;
                    Ok(())
                })
                .await
                .unwrap();
                assert!(started.elapsed() < Duration::from_secs(4));
            }
        })
        .await;
        assert_eq!(app.notes().await, 100);
        let done = async {
            while app
                .queued()
                .await
                .iter()
                .any(|job| job.status != crate::bgworker::JobStatus::Completed)
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), done)
            .await
            .expect("the worker finishes every job");
        assert_eq!(app.count().await, 50);
        queue.shutdown().unwrap();
        worker.await.unwrap().unwrap();
    }

    /// The commit rouses the worker, not the statement: before it there is nothing to find.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_commit_starts_the_jobs_queued_in_it_at_once() {
        for queue_file in ["app.sqlite", "queue.sqlite"] {
            let dir = folder();
            let url = sqlite_url(&dir, "app.sqlite");
            let config: SqliteQueueConfig = serde_json::from_value(serde_json::json!({
                "uri": sqlite_url(&dir, queue_file), "num_workers": 1, "poll_interval_sec": 60,
            }))
            .unwrap();
            let queue = sqlt::create_provider(&config, Duration::from_secs(5))
                .await
                .unwrap();
            let inside = queue_file == "app.sqlite";
            let app = App::new("SQLite", &url, queue, inside, vec![Box::new(dir)]).await;
            let ctx = &app.ctx;
            let queue = ctx.queue_provider.clone().unwrap();
            queue.register_job::<Note>(ctx).await.unwrap();
            let worker = {
                let queue = queue.clone();
                tokio::spawn(async move { queue.run(vec![]).await })
            };
            for _ in 0..3 {
                // After the first job the worker finds nothing and waits for a minute.
                tokio::time::sleep(Duration::from_millis(300)).await;
                ctx.db_scope(async || {
                    loco_orm::transaction(async |_tx| -> Result<()> {
                        write().await?;
                        later(ctx).await?;
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        Ok(())
                    })
                    .await
                    .unwrap();
                })
                .await;
                let done = async {
                    while app
                        .queued()
                        .await
                        .iter()
                        .any(|job| job.status != crate::bgworker::JobStatus::Completed)
                    {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                };
                tokio::time::timeout(Duration::from_secs(10), done)
                    .await
                    .expect("the worker runs the job");
            }
            queue.shutdown().unwrap();
            worker.await.unwrap().unwrap();
        }
    }
}
