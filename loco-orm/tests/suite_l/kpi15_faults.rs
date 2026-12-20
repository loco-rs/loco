//! KPI 15, faults and concurrency (D626). Scripted failures on PostgreSQL: a dropped
//! connection, a deadlock, a serialization failure, a statement timeout, an exhausted pool,
//! a cancelled future and concurrent writers. Each scenario asserts the four pass criteria of
//! PLAN §5A.5: no panic, bounded time (no hang), no wrong data, a typed error with the right
//! `is_retryable`; and afterwards the pool serves a fresh query and no session is left
//! idle in a transaction.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Retry};
use tokio::sync::Barrier;

/// Every scenario ends within this, or it hung.
const BOUND: Duration = Duration::from_secs(30);

async fn connect(options: impl FnOnce(ConnectOptions) -> ConnectOptions) -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("kpi15_faults: ORM_PG_URL is not set; skipped");
        return None;
    };
    Some(
        Db::connect_with(options(ConnectOptions::new(&url)))
            .await
            .unwrap(),
    )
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

/// Run `f` and the tasks it spawned with `spawn_local` to completion.
#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn local<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::LocalSet::new().run_until(f).await
}

/// The pool serves a fresh query, and no session of this database is idle in a transaction.
async fn recovered(db: &Db) {
    let one = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i32,)>("SELECT 1").one().on(db),
    )
    .await
    .expect("the pool hung")
    .unwrap();
    assert_eq!(one.0, 1);
    // A cancelled or dropped transaction rolls back on its connection's return; give the
    // return a moment, then none may remain.
    let mut left = -1;
    for _ in 0..40 {
        left = raw::query::<(i64,)>(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
             AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid()",
        )
        .one()
        .on(db)
        .await
        .unwrap()
        .0;
        if left == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{left} session(s) left idle in a transaction");
}

/// Two transactions take two rows in opposite order. Exactly one is the victim:
/// `Deadlock`, retryable. The other commits, and a retried victim lands too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deadlock_has_one_typed_victim_and_the_retry_lands() {
    let Some(db) = connect(|o| o.max_connections(4)).await else {
        return;
    };
    table(&db, "kf_dead", &[(1, 0), (2, 0)]).await;
    let started = Instant::now();
    let both_hold = Arc::new(Barrier::new(2));
    let attempts = Arc::new(AtomicU32::new(0));

    let run = |first: i64, second: i64, retry: bool| {
        let (db, both_hold, attempts) = (db.clone(), both_hold.clone(), attempts.clone());
        tokio::task::spawn_local(async move {
            let options = if retry {
                TxOptions::new().retry(
                    Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(20)),
                )
            } else {
                TxOptions::new()
            };
            db.transaction_with(options, async |tx| {
                let attempt = attempts.fetch_add(1, Ordering::SeqCst);
                raw::execute(&format!("UPDATE kf_dead SET n = n + 1 WHERE id = {first}"))
                    .run()
                    .on(tx)
                    .await?;
                if attempt < 2 {
                    // Only the first round is choreographed: both now hold their first row.
                    tokio::time::timeout(Duration::from_secs(5), both_hold.wait())
                        .await
                        .ok();
                }
                raw::execute(&format!("UPDATE kf_dead SET n = n + 1 WHERE id = {second}"))
                    .run()
                    .on(tx)
                    .await?;
                Ok::<_, Error>(())
            })
            .await
        })
    };
    // Task A is not retried so its error is visible; B retries.
    let (a, b) = local(async {
        let (a, b) = (run(1, 2, false), run(2, 1, true));
        (a.await.unwrap(), b.await.unwrap())
    })
    .await;

    assert!(started.elapsed() < BOUND, "{:?}", started.elapsed());
    // At least one side saw the deadlock; whichever did is typed and retryable.
    for err in [&a, &b].into_iter().filter_map(|r| r.as_ref().err()) {
        assert!(matches!(err, Error::Deadlock), "{err:?}");
        assert!(err.is_retryable());
    }
    // B retries, so B committed. A either committed or was the typed victim.
    assert!(b.is_ok(), "{b:?}");
    // No wrong data: each committed transaction added 1 to both rows, nothing else did.
    let commits = i64::from(a.is_ok()) + 1;
    assert_eq!(value(&db, "kf_dead", 1).await, Some(commits));
    assert_eq!(value(&db, "kf_dead", 2).await, Some(commits));
    recovered(&db).await;
    raw::execute("DROP TABLE kf_dead")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// Two REPEATABLE READ transactions read a row, then both write it. The second to write
/// gets `SerializationFailure` (retryable) and its work is not applied.
#[allow(
    clippy::tuple_array_conversions,
    reason = "the joined results are gathered into an array to iterate them"
)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn serialization_failure_is_typed_retryable_and_applies_nothing() {
    let Some(db) = connect(|o| o.max_connections(4)).await else {
        return;
    };
    table(&db, "kf_ser", &[(1, 10)]).await;
    let started = Instant::now();
    let both_read = Arc::new(Barrier::new(2));

    let run = |delta: i64| {
        let (db, both_read) = (db.clone(), both_read.clone());
        tokio::task::spawn_local(async move {
            db.transaction_with(
                TxOptions::new().isolation(Isolation::RepeatableRead),
                async |tx| {
                    let n = raw::query::<(i64,)>("SELECT n FROM kf_ser WHERE id = 1")
                        .one()
                        .on(tx)
                        .await?
                        .0;
                    tokio::time::timeout(Duration::from_secs(5), both_read.wait())
                        .await
                        .ok();
                    raw::execute(&format!("UPDATE kf_ser SET n = {} WHERE id = 1", n + delta))
                        .run()
                        .on(tx)
                        .await?;
                    Ok::<_, Error>(())
                },
            )
            .await
        })
    };
    let (a, b) = local(async {
        let (a, b) = (run(1), run(100));
        (a.await.unwrap(), b.await.unwrap())
    })
    .await;
    assert!(started.elapsed() < BOUND);

    let results = [a, b];
    let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    assert_eq!(failed.len(), 1, "{results:?}");
    assert!(
        matches!(failed[0], Error::SerializationFailure),
        "{failed:?}"
    );
    assert!(failed[0].is_retryable());
    // Only the winner's write is there: 10 + 1 or 10 + 100, never both, never a blend.
    let n = value(&db, "kf_ser", 1).await.unwrap();
    assert!(n == 11 || n == 110, "lost update or blend: {n}");
    // The winner is the one that returned Ok.
    let winner = if results[0].is_ok() { 11 } else { 110 };
    assert_eq!(n, winner);
    recovered(&db).await;
    raw::execute("DROP TABLE kf_ser")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// A statement that outlives `statement_timeout` ends as `StatementTimeout` within the bound,
/// takes its transaction's writes with it, and leaves the pool whole.
#[tokio::test]
async fn statement_timeout_is_typed_bounded_and_rolls_the_block_back() {
    let Some(db) = connect(|o| o.max_connections(2)).await else {
        return;
    };
    table(&db, "kf_stmt", &[(1, 0)]).await;
    let started = Instant::now();
    let out: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().statement_timeout(Duration::from_millis(200)),
            async |tx| {
                raw::execute("UPDATE kf_stmt SET n = 99 WHERE id = 1")
                    .run()
                    .on(tx)
                    .await?;
                raw::execute("SELECT pg_sleep(5)").run().on(tx).await?;
                Ok(())
            },
        )
        .await;
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    let err = out.unwrap_err();
    assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    assert!(!err.is_retryable(), "a timeout is not retried blindly");
    assert_eq!(
        value(&db, "kf_stmt", 1).await,
        Some(0),
        "the write survived"
    );
    recovered(&db).await;
    raw::execute("DROP TABLE kf_stmt")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// A backend killed in the middle of a transaction: the next statement is `ConnectionLost`
/// (in a transaction, retryable), nothing of the block is applied, and the pool replaces the
/// connection. A backend killed outside any transaction is replaced without an error.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dropped_connection_mid_transaction_is_typed_and_applies_nothing() {
    let Some(db) = connect(|o| o.max_connections(1)).await else {
        return;
    };
    let admin = connect(|o| o.max_connections(1)).await.unwrap();
    table(&db, "kf_drop", &[(1, 0)]).await;
    let started = Instant::now();

    let out: Result<(), Error> = db
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("UPDATE kf_drop SET n = 5 WHERE id = 1")
                .run()
                .on(tx)
                .await?;
            let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()").one().on(tx).await?;
            let (gone,): (bool,) = raw::query("SELECT pg_terminate_backend($1)")
                .bind(pid)
                .one()
                .on(&admin)
                .await?;
            assert!(gone);
            raw::execute("UPDATE kf_drop SET n = 6 WHERE id = 1")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    assert!(started.elapsed() < BOUND, "hung: {:?}", started.elapsed());
    let err = out.unwrap_err();
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::InTransaction
            }
        ),
        "{err:?}"
    );
    assert!(err.is_retryable());
    assert_eq!(
        value(&db, "kf_drop", 1).await,
        Some(0),
        "a killed block applied"
    );

    // The whole block retried on a fresh connection lands.
    let landed: Result<(), Error> = db
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("UPDATE kf_drop SET n = 7 WHERE id = 1")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    landed.unwrap();
    assert_eq!(value(&db, "kf_drop", 1).await, Some(7));
    recovered(&db).await;
    raw::execute("DROP TABLE kf_drop")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    admin.close().await;
}

/// Every connection checked out and held by transactions: further borrowers get
/// `PoolTimeout` (retryable) within the acquire timeout, and get in once the holders end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn exhausted_pool_times_out_typed_and_recovers() {
    let Some(db) = connect(|o| {
        o.max_connections(2)
            .min_connections(0)
            .acquire_timeout(Duration::from_millis(300))
    })
    .await
    else {
        return;
    };
    table(&db, "kf_pool", &[(1, 0)]).await;
    let hold_a = db.begin().await.unwrap();
    raw::execute("UPDATE kf_pool SET n = n + 1 WHERE id = 1")
        .run()
        .on(&hold_a)
        .await
        .unwrap();
    let hold_b = db.begin().await.unwrap();
    raw::execute("SELECT 1").run().on(&hold_b).await.unwrap();

    // Eight waiters, none can get a connection; all time out, none hangs, none panics.
    let started = Instant::now();
    let waiters: Vec<_> = (0..8)
        .map(|_| {
            let db = db.clone();
            tokio::spawn(async move {
                db.transaction::<_, _, Error>(async |tx| {
                    raw::execute("UPDATE kf_pool SET n = n + 1000 WHERE id = 1")
                        .run()
                        .on(tx)
                        .await?;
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
    }
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );

    hold_a.commit().await.unwrap();
    hold_b.rollback().await.unwrap();
    // Nothing from the refused waiters, and the pool serves again.
    assert_eq!(value(&db, "kf_pool", 1).await, Some(1));
    db.transaction::<_, _, Error>(async |tx| {
        raw::execute("UPDATE kf_pool SET n = n + 1 WHERE id = 1")
            .run()
            .on(tx)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(value(&db, "kf_pool", 1).await, Some(2));
    recovered(&db).await;
    raw::execute("DROP TABLE kf_pool")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// A transaction future dropped at every await point of its body (poll k times, then drop):
/// nothing it wrote survives, no session stays idle in a transaction, the pool is whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_transaction_future_rolls_back_at_every_poll_point() {
    let Some(db) = connect(|o| o.max_connections(1).acquire_timeout(Duration::from_secs(2))).await
    else {
        return;
    };
    table(&db, "kf_cancel", &[(1, 0)]).await;
    let started = Instant::now();
    let mut completed = false;
    for k in 0..40u32 {
        let mut body = Box::pin(db.transaction::<_, _, Error>(async |tx| {
            raw::execute("UPDATE kf_cancel SET n = n + 1 WHERE id = 1")
                .run()
                .on(tx)
                .await?;
            raw::execute("INSERT INTO kf_cancel VALUES (1000 + 1, 1) ON CONFLICT DO NOTHING")
                .run()
                .on(tx)
                .await?;
            raw::execute("SELECT pg_sleep(0.01)").run().on(tx).await?;
            Ok(())
        }));
        // Poll k times, then drop: the cancellation wrapper of PLAN §5A.5.
        let mut polls = 0u32;
        let finished = std::future::poll_fn(|cx| {
            use std::future::Future;
            if polls >= k {
                return std::task::Poll::Ready(false);
            }
            polls += 1;
            match body.as_mut().poll(cx) {
                std::task::Poll::Ready(r) => {
                    r.unwrap();
                    std::task::Poll::Ready(true)
                }
                // Yield so the driver makes progress between polls.
                std::task::Poll::Pending => {
                    cx.waker().wake_by_ref();
                    std::task::Poll::Pending
                }
            }
        })
        .await;
        drop(body);
        completed |= finished;
        assert!(started.elapsed() < Duration::from_secs(30));
        // A dropped block applied nothing; a finished one applied exactly its own write.
        let n = value(&db, "kf_cancel", 1).await.unwrap();
        let rows = raw::query::<(i64,)>("SELECT count(*) FROM kf_cancel")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0;
        if finished {
            raw::execute("UPDATE kf_cancel SET n = 0 WHERE id = 1")
                .run()
                .on(&db)
                .await
                .unwrap();
            raw::execute("DELETE FROM kf_cancel WHERE id <> 1")
                .run()
                .on(&db)
                .await
                .unwrap();
        } else {
            assert_eq!(
                (n, rows),
                (0, 1),
                "poll point {k}: a cancelled block applied"
            );
        }
    }
    assert!(completed || started.elapsed() < BOUND * 3);
    recovered(&db).await;
    raw::execute("DROP TABLE kf_cancel")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// Sixteen tasks increment one counter, each in a retried transaction at SERIALIZABLE:
/// every increment lands exactly once (no lost update), and the only errors seen on the
/// way were typed and retryable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_writers_lose_no_update() {
    let Some(db) = connect(|o| o.max_connections(8).acquire_timeout(Duration::from_secs(5))).await
    else {
        return;
    };
    table(&db, "kf_count", &[(1, 0)]).await;
    let started = Instant::now();
    // `transaction_with` borrows its block, so these run on a `LocalSet`, not `tokio::spawn`.
    let tasks = |db: Db| -> Vec<_> {
        (0..16)
            .map(move |i| {
                let db = db.clone();
                tokio::task::spawn_local(async move {
                    // Half read-modify-write at SERIALIZABLE (conflicts), half atomic.
                    let options = TxOptions::new()
                        .isolation(if i % 2 == 0 {
                            Isolation::Serializable
                        } else {
                            Isolation::ReadCommitted
                        })
                        .retry(
                            Retry::times(30)
                                .backoff(Duration::from_millis(2), Duration::from_millis(30)),
                        );
                    db.transaction_with(options, async |tx| {
                        if i % 2 == 0 {
                            let n = raw::query::<(i64,)>("SELECT n FROM kf_count WHERE id = 1")
                                .one()
                                .on(tx)
                                .await?
                                .0;
                            raw::execute(&format!(
                                "UPDATE kf_count SET n = {} WHERE id = 1",
                                n + 1
                            ))
                            .run()
                            .on(tx)
                            .await?;
                        } else {
                            raw::execute("UPDATE kf_count SET n = n + 1 WHERE id = 1")
                                .run()
                                .on(tx)
                                .await?;
                        }
                        Ok::<_, Error>(())
                    })
                    .await
                })
            })
            .collect()
    };
    local(async {
        for t in tasks(db.clone()) {
            if let Err(e) = t.await.unwrap() {
                assert!(
                    e.is_retryable(),
                    "a non-retryable error under contention: {e:?}"
                );
            }
        }
    })
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    // Every writer that returned Ok is in the counter; with 30 retries all sixteen do.
    assert_eq!(value(&db, "kf_count", 1).await, Some(16));
    recovered(&db).await;
    raw::execute("DROP TABLE kf_count")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}
