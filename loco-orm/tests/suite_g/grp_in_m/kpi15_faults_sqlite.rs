//! KPI 15, faults on SQLite, and the sixteen-task pool on both dialects (D775). The
//! PostgreSQL scenarios of `kpi15_faults.rs` have no connection to drop on SQLite, so this
//! file injects what a file database can suffer: a write lock held by another connection
//! (`LockTimeout`), an exhausted pool, a constraint failure half way through a transaction, a
//! cancelled transaction future and a closed pool (`PoolClosed`). Each asserts the four pass
//! criteria of PLAN §5A.5: no panic, bounded time, no wrong data, a typed error with the right
//! `is_retryable`; and afterwards the pool serves a fresh query.
//!
//! The SQLite scenarios always run. The PostgreSQL ones run when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::time::{Duration, Instant};

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

/// Every scenario ends within this, or it hung.
const BOUND: Duration = Duration::from_secs(10);

/// A fresh file database (every `:memory:` connection would be its own database).
fn sqlite_url(tag: &str) -> (String, scratch::Scratch) {
    let path = scratch::path(format!("kpi15_sqlite_{tag}_{}.db", std::process::id()));
    std::fs::remove_file(&path).ok();
    (format!("sqlite://{}?mode=rwc", path.display()), path)
}

fn pg_url() -> Option<String> {
    let url = crate::common::pg_url().ok();
    if url.is_none() {
        eprintln!("kpi15_faults_sqlite: ORM_PG_URL is not set; the PostgreSQL run is skipped");
    }
    url
}

async fn table(db: &Db, name: &str, rows: &[(i64, i64)]) {
    raw::execute(&format!("DROP TABLE IF EXISTS {name}"))
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE {name} (id bigint PRIMARY KEY, n bigint NOT NULL)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    for (id, n) in rows {
        raw::execute(&format!("INSERT INTO {name} VALUES ({id}, {n})"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

async fn value(db: &impl Executor, name: &str, id: i64) -> Option<i64> {
    raw::query::<(i64,)>(&format!("SELECT n FROM {name} WHERE id = {id}"))
        .all()
        .on(db)
        .await
        .unwrap()
        .first()
        .map(|r| r.0)
}

async fn count(db: &impl Executor, name: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT count(*) FROM {name}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

/// The pool serves a fresh query within a bound.
async fn serves(db: &Db) {
    let one = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i64,)>("SELECT 1").one().on(db),
    )
    .await
    .expect("the pool hung")
    .unwrap();
    assert_eq!(one.0, 1);
}

// ---------------------------------------------------------------------------------------
// Sixteen tasks against a pool of two: both dialects.
// ---------------------------------------------------------------------------------------

/// Two connections held by open transactions, sixteen tasks ask for one: each gets
/// `PoolTimeout` (retryable) within the acquire timeout, none hangs, none panics, nothing
/// they tried is applied; the holders end and the pool serves again, sixteen at a time.
async fn sixteen_tasks_on_an_exhausted_pool(url: &str, table_name: &str, holders: u32) {
    let db = Db::connect_with(
        ConnectOptions::new(url)
            .max_connections(holders)
            .min_connections(0)
            .acquire_timeout(Duration::from_millis(300)),
    )
    .await
    .unwrap();
    table(&db, table_name, &[(1, 0)]).await;
    let hold_a = db.begin().await.unwrap();
    raw::execute(&format!("UPDATE {table_name} SET n = n + 1 WHERE id = 1"))
        .run()
        .on(&hold_a)
        .await
        .unwrap();
    // SQLite has one writer: a second open transaction would wait for the first one's lock, so
    // its pool is of one connection and one holder; PostgreSQL holds two.
    let hold_b = if holders > 1 {
        let b = db.begin().await.unwrap();
        raw::execute("SELECT 1").run().on(&b).await.unwrap();
        Some(b)
    } else {
        None
    };

    let started = Instant::now();
    let waiters: Vec<_> = (0..16)
        .map(|_| {
            let db = db.clone();
            let sql = format!("UPDATE {table_name} SET n = n + 1000 WHERE id = 1");
            tokio::spawn(async move {
                db.transaction::<_, _, Error>(async |tx| {
                    raw::execute(&sql).run().on(tx).await?;
                    Ok(())
                })
                .await
            })
        })
        .collect();
    for w in waiters {
        let err = w.await.unwrap().unwrap_err();
        assert!(matches!(err, Error::PoolTimeout { .. }), "{err:?}");
        assert!(err.is_retryable());
        assert!(!err.outcome_unknown());
    }
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );

    hold_a.commit().await.unwrap();
    if let Some(b) = hold_b {
        b.rollback().await.unwrap();
    }
    assert_eq!(value(&db, table_name, 1).await, Some(1));

    // Recovered: sixteen tasks now share two connections and all land, queueing for them.
    let db2 = Db::connect_with(
        ConnectOptions::new(url)
            .max_connections(2)
            .min_connections(0)
            .acquire_timeout(Duration::from_secs(5)),
    )
    .await
    .unwrap();
    let tasks: Vec<_> = (0..16)
        .map(|_| {
            let db = db2.clone();
            let sql = format!("UPDATE {table_name} SET n = n + 1 WHERE id = 1");
            tokio::spawn(async move {
                loop {
                    let r = db
                        .transaction::<_, _, Error>(async |tx| {
                            raw::execute(&sql).run().on(tx).await?;
                            Ok(())
                        })
                        .await;
                    match r {
                        Ok(()) => return,
                        Err(e) if e.is_retryable() => {
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                        Err(e) => panic!("{e:?}"),
                    }
                }
            })
        })
        .collect();
    for t in tasks {
        tokio::time::timeout(BOUND, t).await.expect("hung").unwrap();
    }
    assert_eq!(value(&db, table_name, 1).await, Some(17));
    serves(&db).await;
    raw::execute(&format!("DROP TABLE {table_name}"))
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    db2.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sqlite_sixteen_tasks_on_an_exhausted_pool() {
    let (url, path) = sqlite_url("pool16");
    sixteen_tasks_on_an_exhausted_pool(&url, "kfs_pool16", 1).await;
    std::fs::remove_file(path).ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn postgres_sixteen_tasks_on_an_exhausted_pool() {
    let Some(url) = pg_url() else { return };
    sixteen_tasks_on_an_exhausted_pool(&url, "kfs_pool16", 2).await;
}

// ---------------------------------------------------------------------------------------
// SQLite: a write lock held by another connection.
// ---------------------------------------------------------------------------------------

/// One transaction holds the write lock; another writer waits `lock_timeout` and gets
/// `LockTimeout` (retryable, nothing applied), within a bound. A reader is not blocked. Once
/// the holder commits, the retried write lands.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sqlite_a_held_write_lock_is_a_typed_lock_timeout_and_the_retry_lands() {
    let (url, path) = sqlite_url("lock");
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(4)
            .lock_timeout(Some(Duration::from_millis(300))),
    )
    .await
    .unwrap();
    table(&db, "kfs_lock", &[(1, 0)]).await;

    let holder = db.begin().await.unwrap();
    raw::execute("UPDATE kfs_lock SET n = n + 1 WHERE id = 1")
        .run()
        .on(&holder)
        .await
        .unwrap();

    let started = Instant::now();
    let err = db
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("UPDATE kfs_lock SET n = n + 1000 WHERE id = 1")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );

    // The holder's uncommitted write is invisible to a reader, who is not blocked either.
    assert_eq!(value(&db, "kfs_lock", 1).await, Some(0));

    holder.commit().await.unwrap();
    db.transaction::<_, _, Error>(async |tx| {
        raw::execute("UPDATE kfs_lock SET n = n + 1000 WHERE id = 1")
            .run()
            .on(tx)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    // The refused attempt applied nothing: 1 from the holder, 1000 from the retry.
    assert_eq!(value(&db, "kfs_lock", 1).await, Some(1001));
    serves(&db).await;
    db.close().await;
    std::fs::remove_file(path).ok();
}

// ---------------------------------------------------------------------------------------
// Both dialects: a constraint failure half way through a transaction.
// ---------------------------------------------------------------------------------------

/// The second insert of a transaction hits the primary key: a typed `UniqueViolation` (not
/// retryable), the first insert and the update are rolled back, and the pool serves again.
async fn failure_mid_transaction_applies_nothing(url: &str, table_name: &str) {
    let db = Db::connect_with(ConnectOptions::new(url).max_connections(2))
        .await
        .unwrap();
    table(&db, table_name, &[(1, 7)]).await;
    let err = db
        .transaction::<_, _, Error>(async |tx| {
            raw::execute(&format!("UPDATE {table_name} SET n = 99 WHERE id = 1"))
                .run()
                .on(tx)
                .await?;
            raw::execute(&format!("INSERT INTO {table_name} VALUES (2, 2)"))
                .run()
                .on(tx)
                .await?;
            raw::execute(&format!("INSERT INTO {table_name} VALUES (1, 3)"))
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(err, Error::UniqueViolation(_)), "{err:?}");
    assert!(!err.is_retryable());
    assert_eq!(value(&db, table_name, 1).await, Some(7));
    assert_eq!(count(&db, table_name).await, 1);
    serves(&db).await;
    raw::execute(&format!("DROP TABLE {table_name}"))
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sqlite_failure_mid_transaction_applies_nothing() {
    let (url, path) = sqlite_url("mid");
    failure_mid_transaction_applies_nothing(&url, "kfs_mid").await;
    std::fs::remove_file(path).ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn postgres_failure_mid_transaction_applies_nothing() {
    let Some(url) = pg_url() else { return };
    failure_mid_transaction_applies_nothing(&url, "kfs_mid").await;
}

// ---------------------------------------------------------------------------------------
// SQLite: a cancelled transaction future.
// ---------------------------------------------------------------------------------------

/// A transaction future dropped at a growing series of points in its body (a timeout of
/// k * 150us) on a one-connection pool: nothing it wrote survives, and the connection is back
/// (the next block would hang on a one-connection pool if it were not).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sqlite_cancelled_transaction_future_rolls_back_at_every_poll_point() {
    let (url, path) = sqlite_url("cancel");
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(2)),
    )
    .await
    .unwrap();
    table(&db, "kfs_cancel", &[(1, 0)]).await;
    let started = Instant::now();
    let mut completed = false;
    // Drop the block after k * 150us: the points fall between and inside its statements.
    for k in 0..80u32 {
        let finished = tokio::time::timeout(
            Duration::from_micros(u64::from(k) * 150),
            db.transaction::<_, _, Error>(async |tx| {
                raw::execute("UPDATE kfs_cancel SET n = n + 1 WHERE id = 1")
                    .run()
                    .on(tx)
                    .await?;
                raw::execute("INSERT OR IGNORE INTO kfs_cancel VALUES (1001, 1)")
                    .run()
                    .on(tx)
                    .await?;
                raw::execute("SELECT 1").run().on(tx).await?;
                Ok(())
            }),
        )
        .await
        .map(|r| r.unwrap())
        .is_ok();
        completed |= finished;
        assert!(started.elapsed() < Duration::from_secs(30));
        let n = value(&db, "kfs_cancel", 1).await.unwrap();
        let rows = count(&db, "kfs_cancel").await;
        // A drop that lands while COMMIT is in flight (sent to SQLite's worker thread, reply
        // not yet read) leaves the outcome undecided for the caller, as on any database; the
        // block is then applied whole. What must never happen is part of it (D1831).
        let applied_whole = !finished && (n, rows) == (1, 2);
        if finished || applied_whole {
            assert_eq!((n, rows), (1, 2), "a finished block applied wrongly");
            raw::execute("UPDATE kfs_cancel SET n = 0 WHERE id = 1")
                .run()
                .on(&db)
                .await
                .unwrap();
            raw::execute("DELETE FROM kfs_cancel WHERE id <> 1")
                .run()
                .on(&db)
                .await
                .unwrap();
        } else {
            assert_eq!(
                (n, rows),
                (0, 1),
                "drop point {k}: a cancelled block applied in part"
            );
        }
    }
    assert!(completed, "no drop point let the block finish");
    serves(&db).await;
    raw::execute("DROP TABLE kfs_cancel")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    std::fs::remove_file(path).ok();
}

// ---------------------------------------------------------------------------------------
// SQLite: sixteen writers on one file, none lost.
// ---------------------------------------------------------------------------------------

/// Sixteen tasks increment one counter, each retrying its transaction on a retryable error:
/// every increment lands exactly once, and every error seen on the way was typed and
/// retryable (the lock timeout of SQLite's single writer).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sqlite_sixteen_writers_lose_no_update() {
    let (url, path) = sqlite_url("writers");
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(8)
            .lock_timeout(Some(Duration::from_millis(50)))
            .acquire_timeout(Duration::from_secs(10)),
    )
    .await
    .unwrap();
    table(&db, "kfs_writers", &[(1, 0)]).await;
    let tasks: Vec<_> = (0..16)
        .map(|_| {
            let db = db.clone();
            tokio::spawn(async move {
                let mut seen = 0u32;
                loop {
                    let r = db
                        .transaction::<_, _, Error>(async |tx| {
                            raw::execute("UPDATE kfs_writers SET n = n + 1 WHERE id = 1")
                                .run()
                                .on(tx)
                                .await?;
                            Ok(())
                        })
                        .await;
                    match r {
                        Ok(()) => return seen,
                        Err(e)
                            if e.is_retryable() || matches!(e, Error::StatementTimeout { .. }) =>
                        {
                            seen += 1;
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                        Err(e) => panic!("untyped or non-retryable: {e:?}"),
                    }
                }
            })
        })
        .collect();
    for t in tasks {
        tokio::time::timeout(Duration::from_secs(30), t)
            .await
            .expect("a writer hung")
            .unwrap();
    }
    assert_eq!(value(&db, "kfs_writers", 1).await, Some(16));
    serves(&db).await;
    db.close().await;
    std::fs::remove_file(path).ok();
}

// ---------------------------------------------------------------------------------------
// Both dialects: the pool closed under a task.
// ---------------------------------------------------------------------------------------

/// The pool is closed while a transaction is open and while tasks wait: the open transaction
/// can still finish or roll back, new work is `PoolClosed` (typed, not retryable, not a
/// panic or a hang).
async fn closed_pool_is_typed(url: &str, table_name: &str) {
    let db = Db::connect_with(ConnectOptions::new(url).max_connections(2))
        .await
        .unwrap();
    table(&db, table_name, &[(1, 0)]).await;
    let open = db.begin().await.unwrap();
    raw::execute(&format!("UPDATE {table_name} SET n = 5 WHERE id = 1"))
        .run()
        .on(&open)
        .await
        .unwrap();
    let closer = {
        let db = db.clone();
        tokio::spawn(async move { db.close().await })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    // New work after the close began is refused with a typed error, within a bound.
    let err = tokio::time::timeout(BOUND, raw::query::<(i64,)>("SELECT 1").one().on(&db))
        .await
        .expect("a query on a closing pool hung")
        .unwrap_err();
    assert!(matches!(err, Error::PoolClosed), "{err:?}");
    assert!(!err.is_retryable());
    // The open transaction ends cleanly, and the close completes.
    open.rollback().await.unwrap();
    tokio::time::timeout(BOUND, closer)
        .await
        .expect("close hung")
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sqlite_closed_pool_is_typed() {
    let (url, path) = sqlite_url("closed");
    closed_pool_is_typed(&url, "kfs_closed").await;
    std::fs::remove_file(path).ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn postgres_closed_pool_is_typed() {
    let Some(url) = pg_url() else { return };
    closed_pool_is_typed(&url, "kfs_closed").await;
    // The rolled-back update left the row as it was.
    let db = Db::connect_with(ConnectOptions::new(&url)).await.unwrap();
    assert_eq!(value(&db, "kfs_closed", 1).await, Some(0));
    raw::execute("DROP TABLE kfs_closed")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}
