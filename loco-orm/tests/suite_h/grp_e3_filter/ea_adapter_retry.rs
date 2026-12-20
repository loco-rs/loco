//! D1957: the Rails `adapter_test` reconnect/retry rows, mapped to the driver's typed
//! behaviour on PostgreSQL. Rails reconnects and retries inside the adapter; here a dead
//! connection is discarded by the pool, the next statement gets a fresh one, and a failure
//! that surfaces is a typed `Error::ConnectionLost` whose phase and `is_retryable()` say
//! whether the caller may run it again.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::time::Duration;

use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Retry};

async fn connect(max: u32) -> Option<Db> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_adapter_retry: ORM_PG_URL is not set; skipped");
        return None;
    };
    Some(
        Db::connect_with(ConnectOptions::new(&url).max_connections(max))
            .await
            .unwrap(),
    )
}

async fn pid(db: &impl Executor) -> i32 {
    raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

async fn kill(admin: &Db, pid: i32) {
    let (gone,): (bool,) = raw::query("SELECT pg_terminate_backend($1)")
        .bind(pid)
        .one()
        .on(admin)
        .await
        .unwrap();
    assert!(gone);
}

/// The tests that call `setup` share one table and run in parallel threads of this
/// binary; the guard keeps one at a time (D1831: verify 124 raced DROP/CREATE).
static TABLE: scratch::Serial = scratch::Serial::new("ea_adapter_retry_TABLE");

async fn setup(db: &Db) -> scratch::SerialGuard {
    let guard = TABLE.lock().await;
    raw::execute("DROP TABLE IF EXISTS ea_ar_posts")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE ea_ar_posts (id serial PRIMARY KEY, title text)")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute("INSERT INTO ea_ar_posts (title) VALUES ('first')")
        .run()
        .on(db)
        .await
        .unwrap();
    guard
}

/// `test_#execute_is_retryable` (`adapter_test.rb:901)`: the server kills the connection; a
/// read that is allowed to retry gets a fresh connection (a different backend).
#[tokio::test]
async fn read_after_a_killed_connection_lands_on_a_fresh_one() {
    let Some(db) = connect(1).await else { return };
    let admin = connect(1).await.unwrap();
    let before = pid(&db).await;
    kill(&admin, before).await;
    // The read may need one more try: the outcome is a typed, retryable `BeforeSend`
    // loss at worst, never a write or a hang.
    let mut after = None;
    for _ in 0..3 {
        match tokio::time::timeout(
            Duration::from_secs(5),
            raw::query::<(i32,)>("SELECT pg_backend_pid()")
                .one()
                .on(&db),
        )
        .await
        .expect("hung")
        {
            Ok((p,)) => {
                after = Some(p);
                break;
            }
            Err(e) => {
                assert!(
                    matches!(
                        e,
                        Error::ConnectionLost {
                            phase: Phase::BeforeSend
                        }
                    ),
                    "{e:?}"
                );
                assert!(e.is_retryable());
            }
        }
    }
    assert_ne!(after.expect("never reconnected"), before);
    db.close().await;
    admin.close().await;
}

/// `test_querying_after_a_failed_non-retryable_query_restores_and_succeeds`
/// (`adapter_test.rb:726)`: after the server drops the connection a write fails typed (it is not
/// retried), and the next read reconnects and succeeds.
#[tokio::test]
async fn failed_write_is_typed_and_the_next_read_restores() {
    let Some(db) = connect(1).await else { return };
    let admin = connect(1).await.unwrap();
    let _table = setup(&db).await;
    kill(&admin, pid(&db).await).await;
    let write = raw::execute("INSERT INTO ea_ar_posts (title) VALUES ('foo')")
        .run()
        .on(&db)
        .await;
    let applied = raw::query::<(i64,)>("SELECT count(*) FROM ea_ar_posts WHERE title = 'foo'")
        .one()
        .on(&admin)
        .await
        .unwrap()
        .0;
    match write {
        Err(Error::ConnectionLost { .. }) => assert_eq!(applied, 0, "a failed write applied"),
        // The pool noticed the dead connection before sending and replaced it.
        Ok(_) => assert_eq!(applied, 1),
        Err(other) => panic!("{other:?}"),
    }
    let rows = raw::query::<(String,)>("SELECT title FROM ea_ar_posts WHERE id = 1")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    raw::execute("DROP TABLE ea_ar_posts")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    admin.close().await;
}

/// `test_does_not_reconnect_and_retry_queries_when_retries_are_disabled` (`adapter_test.rb:874)`:
/// without a `Retry` policy a retryable error in a block surfaces once; the block is not run
/// again.
#[tokio::test]
async fn block_without_a_retry_policy_runs_once() {
    let Some(db) = connect(2).await else { return };
    let admin = connect(1).await.unwrap();
    let runs = std::sync::atomic::AtomicU32::new(0);
    let out: Result<(), Error> = db
        .transaction::<_, _, Error>(async |tx| {
            runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let p = pid(tx).await;
            kill(&admin, p).await;
            raw::execute("SELECT 1").run().on(tx).await?;
            Ok(())
        })
        .await;
    let err = out.unwrap_err();
    assert!(matches!(err, Error::ConnectionLost { .. }), "{err:?}");
    assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 1);
    db.close().await;
    admin.close().await;
}

/// `test_can_reconnect_and_retry_queries_under_limit_when_retry_deadline_is_set`
/// (`adapter_test.rb:862)`: a retry policy runs the block again on a fresh connection when the
/// first attempt lost its connection, and the second attempt lands.
#[tokio::test]
async fn block_with_a_retry_policy_runs_again_and_lands() {
    let Some(db) = connect(2).await else { return };
    let admin = connect(1).await.unwrap();
    let runs = std::sync::atomic::AtomicU32::new(0);
    let out: Result<i32, Error> = db
        .transaction_with(
            TxOptions::new().retry(
                Retry::times(2).backoff(Duration::from_millis(5), Duration::from_millis(20)),
            ),
            async |tx| {
                let attempt = runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if attempt == 0 {
                    let p = pid(tx).await;
                    kill(&admin, p).await;
                }
                let (one,): (i32,) = raw::query("SELECT 1").one().on(tx).await?;
                Ok::<_, Error>(one)
            },
        )
        .await;
    assert_eq!(out.unwrap(), 1);
    assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 2);
    db.close().await;
    admin.close().await;
}

/// `test_invalidates_transaction_on_rollback_error` (`adapter_test.rb:1030)`: an error inside a
/// transaction poisons it; the next statement is `TransactionAborted`, and the block's error
/// rolls the whole transaction back.
#[tokio::test]
async fn an_error_in_a_transaction_invalidates_it() {
    let Some(db) = connect(1).await else { return };
    let _table = setup(&db).await;
    let out: Result<(), Error> = db
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO ea_ar_posts (title) VALUES ('inside')")
                .run()
                .on(tx)
                .await?;
            let boom = raw::execute("SELECT 1/0").run().on(tx).await;
            assert!(boom.is_err());
            let next = raw::execute("SELECT 1").run().on(tx).await.unwrap_err();
            assert!(matches!(next, Error::TransactionAborted), "{next:?}");
            Err(next)
        })
        .await;
    assert!(out.is_err());
    let n = raw::query::<(i64,)>("SELECT count(*) FROM ea_ar_posts")
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
    assert_eq!(n, 1, "the inside insert survived the rollback");
    raw::execute("DROP TABLE ea_ar_posts")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// `test_does_not_reconnect_and_retry_queries_that_exceed_retry_deadline`
/// (`adapter_test.rb:886)`: a retryable failure that comes after the time budget has passed
/// surfaces; the block is not run again. Under the budget (`:862`) it is.
#[tokio::test]
async fn retry_past_its_deadline_surfaces_the_error() {
    let Some(db) = connect(2).await else { return };
    let admin = connect(1).await.unwrap();
    let run = |deadline: Duration, sleep: Duration| {
        let (db, admin) = (db.clone(), admin.clone());
        async move {
            let runs = std::sync::atomic::AtomicU32::new(0);
            let out: Result<(), Error> = db
                .transaction_with(
                    TxOptions::new().retry(
                        Retry::times(3)
                            .backoff(Duration::from_millis(1), Duration::from_millis(2))
                            .deadline(deadline),
                    ),
                    async |tx| {
                        if runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                            tokio::time::sleep(sleep).await;
                            let p = pid(tx).await;
                            kill(&admin, p).await;
                        }
                        raw::execute("SELECT 1").run().on(tx).await?;
                        Ok(())
                    },
                )
                .await;
            (out, runs.load(std::sync::atomic::Ordering::SeqCst))
        }
    };
    let (out, runs) = run(Duration::from_millis(100), Duration::from_millis(300)).await;
    assert!(matches!(out, Err(Error::ConnectionLost { .. })), "{out:?}");
    assert_eq!(runs, 1);
    let (out, runs) = run(Duration::from_secs(5), Duration::from_millis(10)).await;
    out.unwrap();
    assert_eq!(runs, 2);
    db.close().await;
    admin.close().await;
}
