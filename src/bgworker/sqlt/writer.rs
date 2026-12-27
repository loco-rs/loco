//! Writes the jobs that are queued at the same time together.
//!
//! `SQLite` has one writer at a time. The others look again after a pause, which grows to a tenth of
//! a second. So one task of this process writes at a time, and the jobs that arrive meanwhile are
//! written by one statement after it. A caller may stop running at any time, so none writes for others.
use std::{
    fmt::Write as _,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use sqlx::{AssertSqlSafe, SqliteExecutor, SqlitePool};
use tokio::{
    runtime::{Handle, Runtime, RuntimeFlavor},
    sync::oneshot,
};

use super::{JobData, JobId};

/// The most jobs in one statement.
const ROWS: usize = 64;

/// After so many statements in a row the connection goes back to the pool, where others wait too.
const TURNS: usize = 16;

/// A job to write. Its id is its own, so only this process can have put it into the table.
pub(super) struct Row {
    pub(super) id: JobId,
    pub(super) data: JobData,
    pub(super) name: String,
    pub(super) run_at: String,
    pub(super) interval: Option<i64>,
    pub(super) tags: Option<serde_json::Value>,
    pub(super) priority: i32,
}

/// The jobs of a process on their way to the table.
#[derive(Clone, Default)]
pub(super) struct Writer(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// A task writes, and sees to those who wait before it ends.
    writing: bool,
    waiting: Vec<Waiting>,
    /// How many statements were done.
    #[cfg(test)]
    statements: usize,
}

/// A job, and whom to tell once it is written, or why it alone was not.
type Waiting = (Arc<Row>, oneshot::Sender<sqlx::Result<()>>);

impl Writer {
    /// Adds `row` to the table. It is there once this returns.
    pub(super) async fn add(&self, pool: &SqlitePool, row: Row) -> sqlx::Result<()> {
        let row = Arc::new(row);
        let (sender, written) = oneshot::channel();
        let first = {
            let mut state = self.state();
            state.waiting.push((row.clone(), sender));
            !std::mem::replace(&mut state.writing, true)
        };
        if first {
            // Made here, since a runtime that shuts down drops the task before it starts.
            let task = Task {
                writer: self.clone(),
                done: false,
            };
            runtime().spawn(task.write(pool.clone()));
        }
        // No answer: not written, or nobody can tell. An error is then that of the caller's own job.
        match written.await {
            Ok(written) => written,
            Err(_) => insert(&[&row], UNLESS_THERE, pool).await,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The runtime to write on: the caller's if it runs by itself. One of a single thread runs only while
/// somebody waits in it, so a thread of the queue's own stands in for that.
fn runtime() -> Handle {
    static OWN: LazyLock<Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("loco-queue-sqlite")
            .enable_all()
            .build()
            .expect("the runtime that writes jobs starts")
    });
    match Handle::try_current() {
        Ok(here) if here.runtime_flavor() == RuntimeFlavor::MultiThread => here,
        _ => OWN.handle().clone(),
    }
}

/// Writes the jobs that wait. If it goes before that is done, their callers write them.
struct Task {
    writer: Writer,
    /// None waited, and another task may write by now.
    done: bool,
}

impl Task {
    async fn write(mut self, pool: SqlitePool) {
        while let Ok(mut conn) = pool.acquire().await {
            for _ in 0..TURNS {
                let Some(batch) = self.next() else { return };
                let rows: Vec<&Row> = batch.iter().map(|(row, _)| &**row).collect();
                let written = insert(&rows, "", &mut *conn).await;
                #[cfg(test)]
                (self.writer.state().statements += 1);
                if written.is_err() && batch.len() > 1 {
                    // Of one of them, or of all: each caller tries its own.
                    continue;
                }
                let mut written = Some(written);
                for (_, caller) in batch {
                    let _ = caller.send(written.take().unwrap_or(Ok(())));
                }
            }
        }
    }

    /// The jobs of the next statement.
    fn next(&mut self) -> Option<Vec<Waiting>> {
        let mut state = self.writer.state();
        // Whoever gave up does not want the job any more.
        state.waiting.retain(|(_, caller)| !caller.is_closed());
        let count = state.waiting.len().min(ROWS);
        // Under the lock: the next to come starts a task.
        state.writing = count > 0;
        self.done = count == 0;
        let next = (count > 0).then(|| state.waiting.drain(..count).collect());
        drop(state);
        next
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let mut state = self.writer.state();
        state.writing = false;
        state.waiting.clear();
    }
}

/// Ends the statement of a job that may have been written before.
const UNLESS_THERE: &str = " ON CONFLICT (id) DO NOTHING";

/// Adds `rows` to the table, all or none.
async fn insert(rows: &[&Row], end: &str, executor: impl SqliteExecutor<'_>) -> sqlx::Result<()> {
    let mut statement = String::from(
        "INSERT INTO sqlt_loco_queue (id, task_data, name, run_at, interval, tags, priority, \
         status) VALUES ",
    );
    for at in 0..rows.len() {
        let comma = if at == 0 { "" } else { ", " };
        let _ = write!(statement, "{comma}(?, ?, ?, ?, ?, ?, ?, 'ready')");
    }
    statement.push_str(end);
    let mut query = sqlx::query(AssertSqlSafe(statement));
    for row in rows {
        query = query
            .bind(&row.id)
            .bind(&row.data)
            .bind(&row.name)
            .bind(&row.run_at)
            .bind(row.interval)
            .bind(&row.tags)
            .bind(row.priority);
    }
    query.execute(executor).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::{path::Path, time::Duration};

    use sqlx::{pool::PoolConnection, Sqlite};
    use tokio::task::JoinHandle;

    use super::{super::initialize_database, *};

    async fn queue(at: &Path) -> SqlitePool {
        let config = serde_json::json!({
            "uri": format!("sqlite://{}?mode=rwc", at.join("queue.sqlite").display()),
            "max_connections": 4,
            "pragmas": { "busy_timeout": "1000" },
        });
        let pool = super::super::connect(&serde_json::from_value(config).unwrap())
            .await
            .unwrap();
        initialize_database(&pool).await.unwrap();
        pool
    }

    fn dir() -> tree_fs::Tree {
        tree_fs::TreeBuilder::default().drop(true).create().unwrap()
    }

    /// Keeps everybody from writing until [`unlock`].
    async fn lock(pool: &SqlitePool) -> PoolConnection<Sqlite> {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *conn)
            .await
            .unwrap();
        conn
    }

    async fn unlock(mut conn: PoolConnection<Sqlite>) {
        sqlx::query("COMMIT").execute(&mut *conn).await.unwrap();
    }

    fn add(writer: &Writer, pool: &SqlitePool, name: &str) -> JoinHandle<sqlx::Result<()>> {
        let row = Row {
            id: super::super::super::new_job_id(),
            data: serde_json::json!({ "name": name }),
            name: name.to_string(),
            run_at: super::super::timestamp(chrono::Utc::now()),
            interval: None,
            tags: None,
            priority: 0,
        };
        let (writer, pool) = (writer.clone(), pool.clone());
        tokio::spawn(async move { writer.add(&pool, row).await })
    }

    /// Waits until one writes and `count` wait.
    async fn wait_for(writer: &Writer, count: usize) {
        let waits = || {
            let state = writer.state();
            state.writing && state.waiting.len() == count
        };
        while !waits() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    /// Waits until nobody writes: a caller has its answer a moment before the task looks for more.
    async fn wait_for_end(writer: &Writer) {
        let ends = async {
            while writer.state().writing {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), ends)
            .await
            .expect("the task that writes ends");
    }

    async fn names(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar("SELECT name FROM sqlt_loco_queue ORDER BY name")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn jobs_that_arrive_during_a_write_are_written_together() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let locked = lock(&pool).await;
        let mut calls = vec![add(&writer, &pool, "Job")];
        wait_for(&writer, 0).await;
        calls.extend((0..100).map(|_| add(&writer, &pool, "Job")));
        wait_for(&writer, 100).await;
        unlock(locked).await;
        for call in calls {
            call.await.unwrap().unwrap();
        }
        assert_eq!(names(&pool).await.len(), 101);
        assert_eq!(writer.state().statements, 3, "1 job, 64, and then 36");
        let stored: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlt_loco_queue WHERE status = 'ready' AND \
             json_extract(task_data, '$.name') = name",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 101);
    }

    #[tokio::test]
    async fn nobody_is_answered_before_the_commit() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let other = queue(&dir.root).await;
        let locked = lock(&pool).await;
        let first = add(&writer, &pool, "0");
        wait_for(&writer, 0).await;
        let mut calls = vec![(0, first)];
        calls.extend((1..=20).map(|n| (n, add(&writer, &pool, &n.to_string()))));
        wait_for(&writer, 20).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(calls.iter().all(|(_, call)| !call.is_finished()));
        let seen = calls.into_iter().map(|(n, call)| {
            let other = other.clone();
            async move {
                call.await.unwrap().unwrap();
                // Another connection sees only what is committed.
                assert!(names(&other).await.contains(&n.to_string()), "{n}");
            }
        });
        let seen = futures_util::future::join_all(seen);
        unlock(locked).await;
        seen.await;
    }

    #[tokio::test]
    async fn when_the_database_stays_locked_each_caller_gets_the_error() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let other = queue(&dir.root).await;
        let locked = lock(&other).await;
        let mut calls = vec![add(&writer, &pool, "Lost")];
        wait_for(&writer, 0).await;
        calls.extend((0..5).map(|_| add(&writer, &pool, "Lost")));
        for call in calls {
            let err = call.await.unwrap().unwrap_err();
            assert!(err.to_string().contains("database is locked"), "{err}");
        }
        unlock(locked).await;
        add(&writer, &pool, "Next").await.unwrap().unwrap();
        assert_eq!(names(&pool).await, ["Next"]);
    }

    #[tokio::test]
    async fn when_the_disk_is_full_each_caller_gets_the_error() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        // The limit is that of a connection.
        let mut conns = Vec::new();
        for _ in 0..4 {
            conns.push(pool.acquire().await.unwrap());
        }
        for conn in &mut conns {
            sqlx::query("PRAGMA max_page_count = 1")
                .execute(&mut **conn)
                .await
                .unwrap();
        }
        drop(conns);
        let large = "x".repeat(100_000);
        let locked = lock(&pool).await;
        let mut calls = vec![add(&writer, &pool, &large)];
        wait_for(&writer, 0).await;
        calls.extend((0..5).map(|_| add(&writer, &pool, &large)));
        wait_for(&writer, 5).await;
        unlock(locked).await;
        for call in calls {
            let err = call.await.unwrap().unwrap_err();
            assert!(err.to_string().contains("full"), "{err}");
        }
        let space = queue(&dir.root).await;
        assert!(names(&space).await.is_empty());
        add(&writer, &space, "Next").await.unwrap().unwrap();
        assert_eq!(names(&space).await, ["Next"]);
    }

    #[tokio::test]
    async fn a_runtime_that_nobody_runs_any_more_holds_up_nobody() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let locked = lock(&pool).await;
        let (left, is_left) = oneshot::channel();
        let (end, ended) = std::sync::mpsc::channel::<()>();
        let helper = std::thread::spawn({
            let (pool, writer) = (pool.clone(), writer.clone());
            move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                runtime.block_on(async { add(&writer, &pool, "A").await.unwrap().unwrap() });
                let _ = left.send(());
                // It is still there, but does not run its tasks.
                let _ = ended.recv();
            }
        });
        wait_for(&writer, 0).await;
        let waits = add(&writer, &pool, "B");
        wait_for(&writer, 1).await;
        unlock(locked).await;
        is_left.await.unwrap();
        let written = tokio::time::timeout(Duration::from_secs(10), waits).await;
        let _ = end.send(());
        helper.join().unwrap();
        written.expect("it is written").unwrap().unwrap();
        assert_eq!(names(&pool).await, ["A", "B"]);
    }

    #[tokio::test]
    async fn a_caller_that_is_not_polled_holds_up_nobody() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let row = Row {
            id: super::super::super::new_job_id(),
            data: serde_json::Value::Null,
            name: "A".to_string(),
            run_at: super::super::timestamp(chrono::Utc::now()),
            interval: None,
            tags: None,
            priority: 0,
        };
        let mut started = Box::pin(writer.add(&pool, row));
        assert!(futures_util::poll!(&mut started).is_pending());
        let other = add(&writer, &pool, "B");
        let written = tokio::time::timeout(Duration::from_secs(10), other).await;
        written.expect("it is written").unwrap().unwrap();
        started.await.unwrap();
        assert_eq!(names(&pool).await, ["A", "B"]);
    }

    #[tokio::test]
    async fn a_job_that_cannot_be_written_fails_alone() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        sqlx::query(
            "CREATE TRIGGER refuse BEFORE INSERT ON sqlt_loco_queue WHEN NEW.name = 'Bad' BEGIN \
             SELECT RAISE(ABORT, 'refused'); END",
        )
        .execute(&pool)
        .await
        .unwrap();
        let locked = lock(&pool).await;
        let first = add(&writer, &pool, "A");
        wait_for(&writer, 0).await;
        let (good, bad) = (add(&writer, &pool, "B"), add(&writer, &pool, "Bad"));
        wait_for(&writer, 2).await;
        unlock(locked).await;
        first.await.unwrap().unwrap();
        good.await.unwrap().unwrap();
        let refused = bad.await.unwrap().unwrap_err();
        assert!(refused.to_string().contains("refused"), "{refused}");
        assert_eq!(names(&pool).await, ["A", "B"]);
    }

    #[tokio::test]
    async fn callers_that_give_up_hold_up_nobody() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let locked = lock(&pool).await;
        let first = add(&writer, &pool, "A");
        wait_for(&writer, 0).await;
        let gone = add(&writer, &pool, "B");
        wait_for(&writer, 1).await;
        let last = add(&writer, &pool, "C");
        wait_for(&writer, 2).await;
        gone.abort();
        first.abort();
        unlock(locked).await;
        last.await.unwrap().unwrap();
        assert!(gone.await.unwrap_err().is_cancelled());
        assert!(!names(&pool).await.contains(&"B".to_string()));
        add(&writer, &pool, "D").await.unwrap().unwrap();
        wait_for_end(&writer).await;
    }

    #[tokio::test]
    async fn a_runtime_that_ends_leaves_nobody_waiting() {
        let dir = dir();
        let (pool, writer) = (queue(&dir.root).await, Writer::default());
        let locked = lock(&pool).await;
        let ending = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        {
            let _ending = ending.enter();
            drop(add(&writer, &pool, "A"));
        }
        wait_for(&writer, 0).await;
        let waits = add(&writer, &pool, "B");
        wait_for(&writer, 1).await;
        ending.shutdown_background();
        unlock(locked).await;
        let written = tokio::time::timeout(Duration::from_secs(10), waits).await;
        written.expect("it is written").unwrap().unwrap();
        assert!(names(&pool).await.contains(&"B".to_string()));
    }
}
