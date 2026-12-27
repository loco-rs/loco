//! SQLite has one writer at a time. Writers of one process wait for it in the order they came, so none is
//! passed over by the ones after it, whatever it writes with: an autocommit statement, a transaction, a
//! leased connection, or another pool on the same file.
#![cfg(feature = "sqlite")]

use std::future::{poll_fn, Future, IntoFuture};
use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::scratch;
use loco_orm::error::TimeoutSource;
use loco_orm::{raw, ConnectOptions, Db, Error, TxOptions};
use tokio::sync::oneshot;

fn file(tag: &str) -> (scratch::Scratch, String) {
    let path = scratch::path(format!(
        "loco-orm-write-queue-{tag}-{}.db",
        std::process::id()
    ));
    let url = format!("sqlite://{}", path.display());
    (path, url)
}

async fn open(url: &str, connections: u32) -> Db {
    let options = ConnectOptions::new(url).max_connections(connections);
    Db::connect_with(options).await.unwrap()
}

async fn create(db: &Db) {
    raw::execute("CREATE TABLE entries (id INTEGER PRIMARY KEY, n INTEGER NOT NULL)")
        .run()
        .on(db)
        .await
        .unwrap();
}

/// Open `count` connections and give them back, so that a writer does not wait for one to open.
async fn warm(db: &Db, count: u32) {
    let mut leases = Vec::new();
    for _ in 0..count {
        leases.push(db.acquire().await.unwrap());
    }
    drop(leases);
    while db.pool_status().idle < count as usize {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

/// Run `write`, and say so at the first time it has to wait. On a warm pool, that is in the queue.
async fn queued<T>(write: impl IntoFuture<Output = T>, waits: oneshot::Sender<()>) -> T {
    let (mut write, mut waits) = (pin!(write.into_future()), Some(waits));
    poll_fn(|cx| {
        let polled = write.as_mut().poll(cx);
        if polled.is_pending()
            && let Some(waits) = waits.take()
        {
            waits.send(()).unwrap();
        }
        polled
    })
    .await
}

const INSERT: &str = "INSERT INTO entries (n) VALUES (?)";

async fn numbers(db: &Db) -> Vec<i64> {
    raw::query::<(i64,)>("SELECT n FROM entries ORDER BY id")
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n,)| n)
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn writers_are_served_in_the_order_they_came() {
    let (_guard, url) = file("order");
    let db = open(&url, 40).await;
    let other = open(&url, 40).await;
    create(&db).await;
    warm(&db, 40).await;
    warm(&other, 40).await;
    let holder = db.begin().await.unwrap();
    raw::execute(INSERT)
        .bind(-1_i64)
        .run()
        .on(&holder)
        .await
        .unwrap();

    let mut writers = Vec::new();
    for n in 0..32_i64 {
        let (db, other) = (db.clone(), other.clone());
        let (waits, waiting) = oneshot::channel();
        writers.push(tokio::spawn(async move {
            let insert = raw::execute(INSERT).bind(n).run();
            match n % 5 {
                0 => {
                    let tx = queued(db.begin(), waits).await.unwrap();
                    insert.on(&tx).await.unwrap();
                    tx.commit().await.unwrap();
                }
                1 => {
                    queued(insert.on(&other), waits).await.unwrap();
                }
                2 => {
                    let conn = db.acquire().await.unwrap();
                    queued(insert.on(&conn), waits).await.unwrap();
                }
                3 => {
                    let tx = db.begin_with(TxOptions::new().deferred()).await.unwrap();
                    queued(insert.on(&tx), waits).await.unwrap();
                    tx.commit().await.unwrap();
                }
                _ => {
                    queued(insert.on(&db), waits).await.unwrap();
                }
            }
        }));
        // The next writer comes when this one is in the queue.
        waiting.await.expect("the writer has to wait");
    }
    holder.commit().await.unwrap();
    for writer in writers {
        writer.await.unwrap();
    }
    assert_eq!(numbers(&db).await, (-1..32).collect::<Vec<_>>());
}

/// Every way a transaction can end lets the next writer in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_transaction_lets_the_next_writer_in_however_it_ends() {
    let (_guard, url) = file("ends");
    let db = open(&url, 4).await;
    create(&db).await;
    let write = async |n: i64| {
        let started = Instant::now();
        raw::execute(INSERT).bind(n).run().on(&db).await.unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "writer {n} waited"
        );
    };
    for (n, how) in ["commit", "rollback", "drop"].into_iter().enumerate() {
        let tx = db.begin().await.unwrap();
        raw::execute(INSERT)
            .bind(100_i64)
            .run()
            .on(&tx)
            .await
            .unwrap();
        match how {
            "commit" => tx.commit().await.unwrap(),
            "rollback" => tx.rollback().await.unwrap(),
            _ => drop(tx),
        }
        write(i64::try_from(n).unwrap()).await;
    }
    // A writer that gave up waiting leaves the queue.
    let holder = db.begin().await.unwrap();
    raw::execute(INSERT)
        .bind(200_i64)
        .run()
        .on(&holder)
        .await
        .unwrap();
    let waiting = raw::execute(INSERT).bind(300_i64);
    assert!(
        tokio::time::timeout(Duration::from_millis(50), waiting.run().on(&db))
            .await
            .is_err()
    );
    holder.commit().await.unwrap();
    write(3).await;
    assert_eq!(numbers(&db).await, [100, 0, 1, 2, 200, 3]);
}

/// Waiting in the queue is bounded by `lock_timeout` and fails as a locked database does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_writer_waits_no_longer_than_the_lock_timeout() {
    let (_guard, url) = file("timeout");
    let options = ConnectOptions::new(&url).lock_timeout(Some(Duration::from_millis(300)));
    let db = Db::connect_with(options).await.unwrap();
    create(&db).await;
    let holder = db.begin().await.unwrap();
    raw::execute(INSERT)
        .bind(1_i64)
        .run()
        .on(&holder)
        .await
        .unwrap();
    let started = Instant::now();
    let autocommit = raw::execute(INSERT).bind(2_i64).run().on(&db).await;
    let after_one = started.elapsed();
    let transaction = db.begin().await.map(|_| 0);
    for (what, result) in [("autocommit", autocommit), ("transaction", transaction)] {
        let error = result.expect_err(what);
        assert!(
            matches!(
                error,
                Error::StatementTimeout {
                    by: TimeoutSource::DatabaseLocked { waited },
                } if waited >= Duration::from_millis(290)
            ),
            "{what}: {error:?}"
        );
    }
    assert!(
        after_one >= Duration::from_millis(290) && after_one < Duration::from_millis(1500),
        "waited {after_one:?}"
    );
    holder.rollback().await.unwrap();
}

/// How the inserts of `callers` tasks that write without a pause went.
struct Run {
    inserts: u64,
    /// The most inserts that began after one and still ended before it.
    passed_by: u64,
    times: Vec<Duration>,
}

async fn hammer(db: &Db, callers: usize, length: Duration) -> Run {
    let begun = Arc::new(AtomicU64::new(0));
    let until = Instant::now() + length;
    let tasks: Vec<_> = (0..callers)
        .map(|_| {
            let (db, begun) = (db.clone(), Arc::clone(&begun));
            tokio::spawn(async move {
                let mut done = Vec::new();
                while Instant::now() < until {
                    let ticket = begun.fetch_add(1, Ordering::SeqCst);
                    let started = Instant::now();
                    raw::execute(INSERT)
                        .bind(1_i64)
                        .run()
                        .on(&db)
                        .await
                        .unwrap();
                    // All begun since, less at most one per caller still going.
                    let since = begun.load(Ordering::SeqCst) - ticket;
                    done.push((started.elapsed(), since));
                }
                done
            })
        })
        .collect();
    let (mut times, mut passed_by) = (Vec::new(), 0);
    for task in tasks {
        for (time, since) in task.await.unwrap() {
            times.push(time);
            passed_by = passed_by.max(since.saturating_sub(callers as u64));
        }
    }
    times.sort_unstable();
    Run {
        inserts: begun.load(Ordering::SeqCst),
        passed_by,
        times,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_insert_is_starved_by_the_ones_after_it() {
    let (_guard, url) = file("starved");
    let db = open(&url, 16).await;
    create(&db).await;
    for callers in [1, 8, 32] {
        let run = hammer(&db, callers, Duration::from_millis(1500)).await;
        let at = |per_mille: usize| run.times[(run.times.len() - 1) * per_mille / 1000];
        println!(
            "{callers} callers: {} inserts, p50 {:?} p99 {:?} slowest {:?}, passed by {}",
            run.inserts,
            at(500),
            at(990),
            at(1000),
            run.passed_by
        );
        // In a fair queue an insert is passed by the few that queue while its thread is off the CPU.
        assert!(
            run.passed_by <= run.inserts / 20,
            "one of {} inserts by {callers} callers was passed by {}",
            run.inserts,
            run.passed_by
        );
    }
}

/// Another program holds the write lock of the file at `url`.
async fn locked_by_another(url: &str) -> sqlx::SqliteConnection {
    let mut other = <sqlx::SqliteConnection as sqlx::Connection>::connect(url)
        .await
        .unwrap();
    sqlx::raw_sql("BEGIN IMMEDIATE")
        .execute(&mut other)
        .await
        .unwrap();
    other
}

/// The time in the queue counts: a writer behind others does not wait for SQLite all over again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_writer_behind_others_waits_one_lock_timeout_in_all() {
    const LIMIT: Duration = Duration::from_secs(1);
    let (_guard, url) = file("total");
    // More writers than connections: the last ones wait for a connection too.
    let options = ConnectOptions::new(&url)
        .max_connections(4)
        .lock_timeout(Some(LIMIT));
    let db = Db::connect_with(options).await.unwrap();
    create(&db).await;
    warm(&db, 4).await;
    let mut other = locked_by_another(&url).await;
    let mut writers = Vec::new();
    for n in 0..12_i64 {
        let db = db.clone();
        writers.push(tokio::spawn(async move {
            let insert = raw::execute(INSERT).bind(n).run();
            let started = Instant::now();
            let (what, result) = match n % 3 {
                0 => ("transaction", db.begin().await.map(drop)),
                1 => ("autocommit", insert.on(&db).await.map(drop)),
                _ => {
                    let tx = db.begin_with(TxOptions::new().deferred()).await.unwrap();
                    // The wait for the connection of an open transaction is not a wait for the lock.
                    let started = Instant::now();
                    let result = insert.on(&tx).await.map(drop);
                    return ("deferred", result, started.elapsed());
                }
            };
            (what, result, started.elapsed())
        }));
    }
    for writer in writers {
        let (what, result, took) = writer.await.unwrap();
        let error = result.expect_err(what);
        assert!(
            matches!(
                error,
                Error::StatementTimeout {
                    by: TimeoutSource::DatabaseLocked { .. },
                }
            ),
            "{what}: {error:?}"
        );
        assert!(took < LIMIT * 3 / 2, "{what} waited {took:?}");
    }
    // No connection keeps the shorter wait.
    sqlx::raw_sql("ROLLBACK").execute(&mut other).await.unwrap();
    let mut leases = Vec::new();
    for _ in 0..4 {
        let conn = db.acquire().await.unwrap();
        let (wait,) = raw::query::<(i64,)>("PRAGMA busy_timeout")
            .one()
            .on(&conn)
            .await
            .unwrap();
        assert_eq!(wait, 1000);
        leases.push(conn);
    }
}

/// A reader waits for no writer, also when writers in the queue have every connection of the pool.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn writers_in_the_queue_do_not_keep_readers_out() {
    let (_guard, url) = file("readers");
    let options = ConnectOptions::new(&url)
        .max_connections(4)
        .lock_timeout(Some(Duration::from_secs(3)));
    let db = Db::connect_with(options).await.unwrap();
    create(&db).await;
    warm(&db, 4).await;
    let mut other = locked_by_another(&url).await;
    let writers: Vec<_> = (0..8)
        .map(|_| {
            let db = db.clone();
            tokio::spawn(async move { db.begin().await.map(drop) })
        })
        .collect();
    while db.pool_status().idle > 0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    let started = Instant::now();
    assert_eq!(numbers(&db).await, [0_i64; 0]);
    let took = started.elapsed();
    assert!(
        took < Duration::from_millis(500),
        "the read waited {took:?}"
    );
    sqlx::raw_sql("ROLLBACK").execute(&mut other).await.unwrap();
    for writer in writers {
        writer.await.unwrap().unwrap();
    }
}
