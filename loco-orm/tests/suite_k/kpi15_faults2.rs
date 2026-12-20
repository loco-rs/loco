//! KPI 15, the scenarios D626/D628 left (D1451): a statement timeout inside a nested
//! savepoint, an exhausted pool while a savepoint is open, a cancelled bulk insert, and a
//! server restart between prepare and execute. Same pass criteria as `kpi15_faults`: no
//! panic, bounded time, no wrong data, a typed error with the right `is_retryable`; and
//! afterwards the pool serves a fresh query and no session is idle in a transaction.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::faultproxy;

use std::time::{Duration, Instant};

use faultproxy::{Mode, Proxy};
use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

const BOUND: Duration = Duration::from_secs(30);

/// The Postgres URL with every session it opens named `tag`, so a check sees this test's
/// sessions only (the tests of this binary run at once, some holding a transaction open).
fn url(tag: &str) -> Option<String> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("kpi15_faults2: ORM_PG_URL is not set; skipped");
        return None;
    };
    let sep = if url.contains('?') { '&' } else { '?' };
    Some(format!("{url}{sep}application_name={tag}"))
}

async fn table(db: &Db, name: &str) {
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
}

async fn ids(db: &impl Executor, name: &str) -> Vec<i64> {
    raw::query::<(i64,)>(&format!("SELECT id FROM {name} ORDER BY id"))
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect()
}

/// The pool serves a fresh query within 5 s, and none of this test's sessions (`tag`) is idle
/// in a transaction (watched from `watch`).
async fn recovered(db: &Db, watch: &Db, tag: &str) {
    let one = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i32,)>("SELECT 1").one().on(db),
    )
    .await
    .expect("the pool hung")
    .unwrap();
    assert_eq!(one.0, 1);
    let mut left = -1;
    for _ in 0..40 {
        left = raw::query::<(i64,)>(&format!(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
             AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid() \
             AND application_name = '{tag}'"
        ))
        .one()
        .on(watch)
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

async fn connect(url: &str, options: impl FnOnce(ConnectOptions) -> ConnectOptions) -> Db {
    Db::connect_with(options(ConnectOptions::new(url)))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------------------------
// 1. statement_timeout inside a nested savepoint
// ---------------------------------------------------------------------------------------

/// The timeout fires inside a nested block. The block's error is `StatementTimeout` (not
/// retryable); the savepoint is rolled back, so the outer transaction is usable again and
/// commits its own writes, without the nested block's.
#[tokio::test]
async fn statement_timeout_in_a_nested_block_leaves_the_outer_transaction_usable() {
    let Some(url) = url("kf2_nested") else { return };
    let db = connect(&url, |o| o.max_connections(2)).await;
    table(&db, "kf2_nested").await;
    let started = Instant::now();
    let caught: std::cell::RefCell<Option<Error>> = std::cell::RefCell::new(None);
    db.transaction_with::<_, _, Error>(
        TxOptions::new().statement_timeout(Duration::from_millis(200)),
        async |tx| {
            raw::execute("INSERT INTO kf2_nested VALUES (1, 1)")
                .run()
                .on(tx)
                .await?;
            let inner = tx
                .transaction::<_, _, Error>(async |sp| {
                    raw::execute("INSERT INTO kf2_nested VALUES (2, 2)")
                        .run()
                        .on(sp)
                        .await?;
                    raw::execute("SELECT pg_sleep(5)").run().on(sp).await?;
                    Ok(())
                })
                .await;
            *caught.borrow_mut() = inner.err();
            // The outer transaction goes on: the savepoint took the aborted state with it.
            raw::execute("INSERT INTO kf2_nested VALUES (3, 3)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        },
    )
    .await
    .unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    let err = caught.into_inner().expect("the nested block succeeded");
    assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    assert!(!err.is_retryable());
    assert_eq!(ids(&db, "kf2_nested").await, vec![1, 3]);
    recovered(&db, &db, "kf2_nested").await;
    raw::execute("DROP TABLE kf2_nested")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// The same timeout, not caught: the whole outer transaction ends with it and applies
/// nothing, even writes made before the savepoint was opened.
#[tokio::test]
async fn statement_timeout_in_a_nested_block_propagates_and_applies_nothing() {
    let Some(url) = url("kf2_nested2") else {
        return;
    };
    let db = connect(&url, |o| o.max_connections(2)).await;
    table(&db, "kf2_nested2").await;
    let started = Instant::now();
    let err = db
        .transaction_with::<_, _, Error>(
            TxOptions::new().statement_timeout(Duration::from_millis(200)),
            async |tx| {
                raw::execute("INSERT INTO kf2_nested2 VALUES (1, 1)")
                    .run()
                    .on(tx)
                    .await?;
                tx.transaction::<_, _, Error>(async |sp| {
                    raw::execute("INSERT INTO kf2_nested2 VALUES (2, 2)")
                        .run()
                        .on(sp)
                        .await?;
                    raw::execute("SELECT pg_sleep(5)").run().on(sp).await?;
                    Ok(())
                })
                .await
            },
        )
        .await
        .unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    assert!(!err.is_retryable());
    assert!(ids(&db, "kf2_nested2").await.is_empty());
    recovered(&db, &db, "kf2_nested2").await;
    raw::execute("DROP TABLE kf2_nested2")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

// ---------------------------------------------------------------------------------------
// 2. pool exhaustion while a nested savepoint is open
// ---------------------------------------------------------------------------------------

/// One connection, held by a transaction with an open savepoint. Borrowers from the pool get
/// `PoolTimeout` (retryable) within the acquire timeout, and the holder is unaffected: it
/// rolls back to its savepoint, keeps writing, and commits exactly its own rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pool_exhausted_while_a_savepoint_is_open_times_out_the_waiters_only() {
    let Some(url) = url("kf2_pool") else { return };
    let watch = connect(&url, |o| o.max_connections(1)).await;
    let db = connect(&url, |o| {
        o.max_connections(1)
            .min_connections(0)
            .acquire_timeout(Duration::from_millis(300))
    })
    .await;
    table(&watch, "kf2_pool").await;
    let tx = db.begin().await.unwrap();
    raw::execute("INSERT INTO kf2_pool VALUES (1, 1)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let sp = tx.savepoint("sp").await.unwrap();
    raw::execute("INSERT INTO kf2_pool VALUES (2, 2)")
        .run()
        .on(&tx)
        .await
        .unwrap();

    let started = Instant::now();
    let waiters: Vec<_> = (0..6)
        .map(|i| {
            let db = db.clone();
            tokio::spawn(async move {
                if i % 2 == 0 {
                    raw::query::<(i32,)>("SELECT 1")
                        .one()
                        .on(&db)
                        .await
                        .map(|_| ())
                } else {
                    db.transaction::<_, _, Error>(async |t| {
                        raw::execute("INSERT INTO kf2_pool VALUES (900, 900)")
                            .run()
                            .on(t)
                            .await?;
                        Ok(())
                    })
                    .await
                }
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

    // The holder is untouched by the refused borrowers.
    sp.rollback_to().await.unwrap();
    raw::execute("INSERT INTO kf2_pool VALUES (3, 3)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    sp.release().await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(ids(&watch, "kf2_pool").await, vec![1, 3]);
    recovered(&db, &watch, "kf2_pool").await;
    raw::execute("DROP TABLE kf2_pool")
        .run()
        .on(&watch)
        .await
        .unwrap();
    db.close().await;
    watch.close().await;
}

/// A block that, by mistake, reaches for the pool while it holds the pool's only connection
/// (the self-deadlock of a one-connection pool) ends `PoolTimeout` within the acquire
/// timeout instead of hanging; inside a nested savepoint the error takes that savepoint
/// back, the outer transaction goes on and commits its own rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pool_reentry_inside_a_savepoint_is_a_typed_timeout_not_a_hang() {
    let Some(url) = url("kf2_reentry") else {
        return;
    };
    let watch = connect(&url, |o| o.max_connections(1)).await;
    let db = connect(&url, |o| {
        o.max_connections(1)
            .min_connections(0)
            .acquire_timeout(Duration::from_millis(300))
    })
    .await;
    table(&watch, "kf2_reentry").await;
    let started = Instant::now();
    let caught: std::cell::RefCell<Option<Error>> = std::cell::RefCell::new(None);
    db.transaction::<_, _, Error>(async |tx| {
        raw::execute("INSERT INTO kf2_reentry VALUES (1, 1)")
            .run()
            .on(tx)
            .await?;
        let inner = tx
            .transaction::<_, _, Error>(async |sp| {
                raw::execute("INSERT INTO kf2_reentry VALUES (2, 2)")
                    .run()
                    .on(sp)
                    .await?;
                // The mistake: a second pool connection, not `sp`.
                raw::execute("INSERT INTO kf2_reentry VALUES (9, 9)")
                    .run()
                    .on(&db.acquire().await?)
                    .await?;
                Ok(())
            })
            .await;
        *caught.borrow_mut() = inner.err();
        raw::execute("INSERT INTO kf2_reentry VALUES (3, 3)")
            .run()
            .on(tx)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    assert!(started.elapsed() < BOUND, "{:?}", started.elapsed());
    let err = caught.into_inner().expect("the re-entry succeeded");
    assert!(matches!(err, Error::PoolTimeout { .. }), "{err:?}");
    assert!(err.is_retryable());
    assert_eq!(ids(&watch, "kf2_reentry").await, vec![1, 3]);
    recovered(&db, &watch, "kf2_reentry").await;
    raw::execute("DROP TABLE kf2_reentry")
        .run()
        .on(&watch)
        .await
        .unwrap();
    db.close().await;
    watch.close().await;
}

// ---------------------------------------------------------------------------------------
// 3. a cancelled future during insert_many
// ---------------------------------------------------------------------------------------

#[model(table_name = "kf2_bulk")]
pub struct Bulk {
    pub id: Id<Bulk, i64>,
    pub code: String,
    pub hits: i32,
}

const ROWS: i32 = 25_000;

fn bulk_rows() -> impl Iterator<Item = loco_orm::Build<Bulk>> {
    (0..ROWS).map(|i| {
        Bulk::new()
            .set(Bulk::code, format!("bulk-{i}"))
            .set(Bulk::hits, i)
    })
}

/// A bulk insert of 25 000 rows runs in several statements inside a transaction of its own.
/// Dropped at any poll point it leaves all of its rows or none, never a part; a drop by a
/// timer (the realistic cancellation) does the same; nothing is left idle in a transaction.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelled_insert_many_is_all_or_nothing() {
    let Some(url) = url("kf2_bulk") else { return };
    let db = connect(&url, |o| {
        o.max_connections(1).acquire_timeout(Duration::from_secs(5))
    })
    .await;
    let watch = connect(&url, |o| o.max_connections(1)).await;
    raw::execute("DROP TABLE IF EXISTS kf2_bulk")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE kf2_bulk (id bigserial PRIMARY KEY, code text NOT NULL, hits integer NOT NULL)",
    )
    .run().on(&db)
    .await
    .unwrap();
    let mut started = Instant::now();
    let mut dropped = 0;
    let mut finished = 0;
    for k in 0..24u32 {
        let mut body = Box::pin(std::future::IntoFuture::into_future(
            Bulk::insert_all(bulk_rows()).run().on(&db),
        ));
        let mut polls = 0u32;
        let done = std::future::poll_fn(|cx| {
            use std::future::Future;
            if polls >= k {
                return std::task::Poll::Ready(false);
            }
            polls += 1;
            match body.as_mut().poll(cx) {
                std::task::Poll::Ready(r) => {
                    assert_eq!(r.unwrap(), ROWS as u64);
                    std::task::Poll::Ready(true)
                }
                std::task::Poll::Pending => {
                    cx.waker().wake_by_ref();
                    std::task::Poll::Pending
                }
            }
        })
        .await;
        drop(body);
        check_all_or_nothing(
            &db,
            &mut started,
            done,
            &mut dropped,
            &mut finished,
            &format!("poll {k}"),
        )
        .await;
        assert!(started.elapsed() < BOUND * 6, "{:?}", started.elapsed());
    }
    // Timer cancellation: some land mid-run, some after the run, none leave a part.
    for ms in [1u64, 3, 8, 20, 50, 120] {
        let out = tokio::time::timeout(
            Duration::from_millis(ms),
            Bulk::insert_all(bulk_rows()).run().on(&db),
        )
        .await;
        let done = match out {
            Ok(r) => {
                assert_eq!(r.unwrap(), ROWS as u64);
                true
            }
            Err(_) => false,
        };
        check_all_or_nothing(
            &db,
            &mut started,
            done,
            &mut dropped,
            &mut finished,
            &format!("{ms} ms"),
        )
        .await;
    }
    assert!(dropped > 0, "no cancellation landed mid-run");
    recovered(&db, &watch, "kf2_bulk").await;
    raw::execute("DROP TABLE kf2_bulk")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    watch.close().await;
}

/// After a drop: zero rows. After a finished run: all of them (then cleared for the next).
async fn check_all_or_nothing(
    db: &Db,
    started: &mut Instant,
    done: bool,
    dropped: &mut u32,
    finished: &mut u32,
    at: &str,
) {
    // The dropped future's connection is returned (and rolled back) asynchronously.
    let mut rows = -1;
    for _ in 0..100 {
        rows = raw::query::<(i64,)>("SELECT count(*) FROM kf2_bulk")
            .one()
            .on(db)
            .await
            .unwrap()
            .0;
        if done || rows == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if done {
        assert_eq!(rows, i64::from(ROWS), "{at}: a finished run lost rows");
        *finished += 1;
    } else {
        // A drop can land after the server applied COMMIT: all rows is as valid as none, a
        // part is never.
        assert!(
            rows == 0 || rows == i64::from(ROWS),
            "{at}: a cancelled run left {rows} row(s), a part of the batch"
        );
        if rows == 0 {
            *dropped += 1;
        }
    }
    // A COMMIT the dropped run had already sent can land after this count: read again until two
    // reads match (5 s cap) so it cannot land after the TRUNCATE and pile onto the next round.
    // The wait is not part of the timed region the caller bounds.
    let settle = Instant::now();
    let mut last = rows;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let now = raw::query::<(i64,)>("SELECT count(*) FROM kf2_bulk")
            .one()
            .on(db)
            .await
            .unwrap()
            .0;
        assert!(
            now == 0 || now == i64::from(ROWS),
            "{at}: a late commit left {now} row(s), a part of the batch"
        );
        if now == last {
            break;
        }
        last = now;
    }
    *started += settle.elapsed();
    raw::execute("TRUNCATE kf2_bulk")
        .run()
        .on(db)
        .await
        .unwrap();
}

// ---------------------------------------------------------------------------------------
// 4. a server restart between prepare and execute
// ---------------------------------------------------------------------------------------

struct Rig {
    proxy: Proxy,
    through: Db,
    direct: Db,
    tag: String,
}

/// A table (`id bigint`, `n bigint`) with one row, and a one-connection pool through the
/// proxy. A statement bound with the text `MARK` reaches the server in two round trips
/// (Parse/Describe, then Bind/Execute); `MARK` is only in the second.
async fn rig(table_name: &str) -> Option<Rig> {
    let url = url(table_name)?;
    let direct = connect(&url, |o| o.max_connections(2)).await;
    table(&direct, table_name).await;
    raw::execute(&format!("INSERT INTO {table_name} VALUES (1, 10)"))
        .run()
        .on(&direct)
        .await
        .unwrap();
    let (proxy, via) = Proxy::start(&url).await;
    let through = connect(&via, |o| {
        o.max_connections(1).acquire_timeout(Duration::from_secs(2))
    })
    .await;
    Some(Rig {
        proxy,
        through,
        direct,
        tag: table_name.to_owned(),
    })
}

const MARK: &str = "7654321";

fn read(table_name: &str) -> String {
    format!("SELECT n FROM {table_name} WHERE id = (SELECT 1 WHERE $1::text = '{MARK}')")
}

/// The statement is prepared, then the server goes away before it is executed: the read is
/// `ConnectionLost` (nothing was sent that could have changed anything, so retryable), within
/// the bound; the same statement then runs on the replacement connection and returns the
/// right row.
#[tokio::test]
async fn restart_between_prepare_and_execute_read() {
    let Some(r) = rig("kf2_prep_r").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: MARK.as_bytes(),
        forward: false,
    });
    let started = Instant::now();
    let err = raw::query::<(i64,)>(&read("kf2_prep_r"))
        .bind(MARK.to_owned())
        .one()
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(started.elapsed() < BOUND, "hung");
    assert!(matches!(err, Error::ConnectionLost { .. }), "{err:?}");
    assert!(err.is_retryable(), "{err:?}");
    // The server was down: stop, then back.
    r.proxy.stop();
    r.proxy.restart().await;
    r.proxy.pass();
    let again = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i64,)>(&read("kf2_prep_r"))
            .bind(MARK.to_owned())
            .one()
            .on(&r.through),
    )
    .await
    .expect("the retry hung")
    .unwrap();
    assert_eq!(again.0, 10, "wrong data after the restart");
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kf2_prep_r")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// A write prepared and cut before it was executed: the client cannot tell it from any other
/// connection loss, so an autocommit write is `ConnectionLost{AutocommitWrite}` (outcome
/// unknown, not retryable) though the table proves it never ran; in a transaction the error
/// is `InTransaction`, retryable, and nothing of the block is applied. A deliberate retry
/// applies the write exactly once.
#[tokio::test]
async fn restart_between_prepare_and_execute_write() {
    let Some(r) = rig("kf2_prep_w").await else {
        return;
    };
    let write = format!("INSERT INTO kf2_prep_w SELECT 2, 20 WHERE $1::text = '{MARK}'");
    // Autocommit.
    r.proxy.mode(Mode::CutOn {
        pattern: MARK.as_bytes(),
        forward: false,
    });
    let err = raw::execute(&write)
        .bind(MARK.to_owned())
        .run()
        .on(&r.through)
        .await
        .unwrap_err();
    // Outside a transaction the client cannot know the write did not run: unknown, so not
    // retried blindly. Here the server never saw it: the table proves the write did not run.
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::AutocommitWrite
            }
        ) && err.outcome_unknown()
            && !err.is_retryable(),
        "{err:?}"
    );
    assert_eq!(
        ids(&r.direct, "kf2_prep_w").await,
        vec![1],
        "the cut write ran"
    );

    // In a transaction: an earlier write of the block goes with it.
    r.proxy.pass();
    let started = Instant::now();
    let err = r
        .through
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO kf2_prep_w VALUES (5, 50)")
                .run()
                .on(tx)
                .await?;
            r.proxy.mode(Mode::CutOn {
                pattern: MARK.as_bytes(),
                forward: false,
            });
            raw::execute(&write)
                .bind(MARK.to_owned())
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(started.elapsed() < BOUND, "hung");
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::InTransaction
            }
        ) && err.is_retryable(),
        "{err:?}"
    );
    assert_eq!(
        ids(&r.direct, "kf2_prep_w").await,
        vec![1],
        "a cut block applied"
    );

    // The retry, once the server is back, applies it exactly once.
    r.proxy.stop();
    r.proxy.restart().await;
    r.proxy.pass();
    let n = raw::execute(&write)
        .bind(MARK.to_owned())
        .run()
        .on(&r.through)
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(ids(&r.direct, "kf2_prep_w").await, vec![1, 2]);
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kf2_prep_w")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// A statement that is already cached on a live connection when the server restarts (the
/// connection is reset, the server forgets its prepared statements): the next execute is a
/// typed, retryable error or, if the pool replaced the connection first, the right data;
/// never wrong data, and the following call succeeds.
#[tokio::test]
async fn restart_after_prepare_cached_statement_recovers() {
    let Some(r) = rig("kf2_prep_c").await else {
        return;
    };
    let sql = read("kf2_prep_c");
    let first = raw::query::<(i64,)>(&sql)
        .bind(MARK.to_owned())
        .one()
        .on(&r.through)
        .await
        .unwrap();
    assert_eq!(first.0, 10);
    r.proxy.stop();
    r.proxy.restart().await;
    let started = Instant::now();
    let second = raw::query::<(i64,)>(&sql)
        .bind(MARK.to_owned())
        .one()
        .on(&r.through)
        .await;
    assert!(started.elapsed() < BOUND, "hung");
    match second {
        Ok(row) => assert_eq!(row.0, 10, "wrong data after the restart"),
        Err(err) => {
            assert!(matches!(err, Error::ConnectionLost { .. }), "{err:?}");
            assert!(err.is_retryable(), "{err:?}");
        }
    }
    let third = raw::query::<(i64,)>(&sql)
        .bind(MARK.to_owned())
        .one()
        .on(&r.through)
        .await
        .unwrap();
    assert_eq!(third.0, 10);
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kf2_prep_c")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}
