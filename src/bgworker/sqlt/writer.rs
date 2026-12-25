//! Writes the jobs that are queued at the same time together.
//!
//! `SQLite` has one writer at a time. The others look again after a pause, which grows to a tenth of
//! a second. So one enqueue of this process writes at a time, and the jobs that arrive meanwhile are
//! written by one statement after it.
use std::{
    fmt::Write as _,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use sqlx::{AssertSqlSafe, SqliteExecutor, SqlitePool};
use tokio::{runtime::Handle, sync::oneshot};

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
    /// Somebody writes, and sees to those who wait when done.
    writing: bool,
    waiting: Vec<Waiting>,
    /// How many statements wrote for others.
    #[cfg(test)]
    statements: usize,
}

/// A job, and whom to tell once it is written.
type Waiting = (Arc<Row>, oneshot::Sender<()>);

impl Writer {
    /// Adds `row` to the table. It is there once this returns.
    pub(super) async fn add(&self, pool: &SqlitePool, row: Row) -> sqlx::Result<()> {
        let written = {
            let mut state = self.state();
            if state.writing {
                let row = Arc::new(row);
                let (sender, written) = oneshot::channel();
                state.waiting.push((row.clone(), sender));
                Ok((row, written))
            } else {
                state.writing = true;
                Err(row)
            }
        };
        match written {
            Err(row) => {
                let _turn = Turn { writer: self, pool };
                insert(&[&row], "", pool).await
            }
            Ok((row, written)) => match written.await {
                Ok(()) => Ok(()),
                // Not written, or nobody can tell. An error is that of the caller's own job.
                Err(_) => insert(&[&row], UNLESS_THERE, pool).await,
            },
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Held by the caller that writes its own job. Then the others are written, also when it gave up.
struct Turn<'a> {
    writer: &'a Writer,
    pool: &'a SqlitePool,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut state = self.writer.state();
        if state.waiting.is_empty() {
            state.writing = false;
            return;
        }
        drop(state);
        // Made here, since a runtime that shuts down drops the task before it starts.
        let rest = Rest {
            writer: self.writer.clone(),
            done: false,
        };
        if let Ok(runtime) = Handle::try_current() {
            runtime.spawn(rest.write(self.pool.clone()));
        }
    }
}

/// Has the jobs that wait to write. If it goes before they are written, their callers write them.
struct Rest {
    writer: Writer,
    /// None waited, and somebody else may write by now.
    done: bool,
}

impl Rest {
    async fn write(mut self, pool: SqlitePool) {
        while let Ok(mut conn) = pool.acquire().await {
            for _ in 0..TURNS {
                let Some(batch) = self.next() else { return };
                let rows: Vec<&Row> = batch.iter().map(|(row, _)| &**row).collect();
                if insert(&rows, "", &mut *conn).await.is_ok() {
                    #[cfg(test)]
                    (self.writer.state().statements += 1);
                    for (_, caller) in batch {
                        let _ = caller.send(());
                    }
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
        // Under the lock: the next to come writes its own.
        state.writing = count > 0;
        self.done = count == 0;
        (count > 0).then(|| state.waiting.drain(..count).collect())
    }
}

impl Drop for Rest {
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
        assert_eq!(writer.state().statements, 2, "64 jobs and then 36");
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
        assert!(!writer.state().writing);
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
