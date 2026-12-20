//! `db-error-classes` (D932): the database's failure classes arrive as typed errors, also inside a
//! nested savepoint block, and the savepoint can be recovered from. Rails
//! `adapters/postgresql/transaction_test.rb` and `transaction_nested_test.rb`; SQLite checks the
//! recoverable nested block.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::raw;
use tokio::sync::Barrier;

async fn pg() -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("db_error_classes: ORM_PG_URL is not set; skipped");
        return None;
    };
    Some(Db::connect(&url).await.unwrap())
}

#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn local<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::LocalSet::new().run_until(f).await
}

async fn reset(db: &Db, tables: &[&str]) {
    for t in tables {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(&format!(
            "CREATE TABLE {t} (id serial PRIMARY KEY, value integer)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
}

async fn values(db: &Db, table: &str) -> Vec<i32> {
    raw::query::<(i32,)>(&format!("SELECT value FROM {table} ORDER BY id"))
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect()
}

/// Two serializable blocks: the left updates and commits after the right has read; the right
/// then writes. `nested` puts the right's failing write in a savepoint block.
#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn serialization_round(db: &Db, nested: bool) -> (Result<(), Error>, Result<(), Error>) {
    reset(db, &["dec_s", "dec_b"]).await;
    raw::execute("INSERT INTO dec_s (value) VALUES (1)")
        .run()
        .on(db)
        .await
        .unwrap();
    let left_wrote = Arc::new(Barrier::new(2));
    let right_read = Arc::new(Barrier::new(2));
    local(async {
        let left = {
            let (db, wrote, read) = (db.clone(), left_wrote.clone(), right_read.clone());
            tokio::task::spawn_local(async move {
                wrote.wait().await;
                // The right block has its snapshot; this one updates and commits.
                read.wait().await;
                db.transaction_with(
                    TxOptions::new().isolation(Isolation::Serializable),
                    async |tx| {
                        raw::execute("UPDATE dec_s SET value = 2")
                            .run()
                            .on(tx)
                            .await?;
                        Ok::<_, Error>(())
                    },
                )
                .await
            })
        };
        let right = {
            let (db, wrote, read) = (db.clone(), left_wrote.clone(), right_read.clone());
            tokio::task::spawn_local(async move {
                db.transaction_with(
                    TxOptions::new().isolation(Isolation::Serializable),
                    async |tx| {
                        // The parent is dirty before the failing statement.
                        raw::execute("INSERT INTO dec_b (value) VALUES (1)")
                            .run()
                            .on(tx)
                            .await?;
                        let sum = raw::query::<(Option<i64>,)>("SELECT sum(value) FROM dec_s")
                            .one()
                            .on(tx)
                            .await?
                            .0
                            .unwrap_or(0);
                        wrote.wait().await;
                        read.wait().await;
                        // Let the left commit.
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        let write = format!("INSERT INTO dec_s (value) VALUES ({sum})");
                        if nested {
                            let inner: Result<(), Error> = tx
                                .transaction(async |sp| {
                                    raw::execute(&write).run().on(sp).await?;
                                    Ok(())
                                })
                                .await;
                            inner?;
                        } else {
                            raw::execute(&write).run().on(tx).await?;
                        }
                        Ok::<_, Error>(())
                    },
                )
                .await
            })
        };
        (left.await.unwrap(), right.await.unwrap())
    })
    .await
}

/// `transaction_test`: a serialization failure. `transaction_nested_test`: the same inside a
/// savepoint block.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn serialization_failure_in_a_transaction_and_a_nested_savepoint() {
    let Some(db) = pg().await else { return };
    for nested in [false, true] {
        let (left, right) = serialization_round(&db, nested).await;
        assert!(left.is_ok(), "{left:?}");
        let err = right.unwrap_err();
        assert!(
            matches!(err, Error::SerializationFailure),
            "nested={nested}: {err:?}"
        );
        assert!(err.is_retryable());
    }
    raw::execute("DROP TABLE dec_s, dec_b")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// `SerializationFailure inside nested SavepointTransaction is recoverable`: the failing
/// statement is rolled back to the savepoint, and the outer transaction goes on and commits.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn serialization_failure_in_a_savepoint_is_recoverable() {
    let Some(db) = pg().await else { return };
    reset(&db, &["dec_rs", "dec_rb"]).await;
    raw::execute("INSERT INTO dec_rs (value) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let started = Arc::new(Barrier::new(2));
    let committed = Arc::new(Barrier::new(2));
    let (left, right) = local(async {
        let left = {
            let (db, started, committed) = (db.clone(), started.clone(), committed.clone());
            tokio::task::spawn_local(async move {
                started.wait().await;
                let out = db
                    .transaction_with(
                        TxOptions::new().isolation(Isolation::Serializable),
                        async |tx| {
                            raw::execute("UPDATE dec_rs SET value = 2")
                                .run()
                                .on(tx)
                                .await?;
                            Ok::<_, Error>(())
                        },
                    )
                    .await;
                committed.wait().await;
                out
            })
        };
        let right = {
            let (db, started, committed) = (db.clone(), started.clone(), committed.clone());
            tokio::task::spawn_local(async move {
                db.transaction_with(
                    TxOptions::new().isolation(Isolation::Serializable),
                    async |tx| {
                        raw::execute("INSERT INTO dec_rb (value) VALUES (0)")
                            .run()
                            .on(tx)
                            .await?;
                        let inner: Result<(), Error> = tx
                            .transaction(async |sp| {
                                let seen =
                                    raw::query::<(Option<i64>,)>("SELECT sum(value) FROM dec_rs")
                                        .one()
                                        .on(sp)
                                        .await?
                                        .0
                                        .unwrap_or(0);
                                started.wait().await;
                                committed.wait().await;
                                raw::execute(&format!(
                                    "INSERT INTO dec_rs (value) VALUES ({seen})"
                                ))
                                .run()
                                .on(sp)
                                .await?;
                                Ok(())
                            })
                            .await;
                        let err = inner.unwrap_err();
                        assert!(matches!(err, Error::SerializationFailure), "{err:?}");
                        // The outer block is usable again.
                        raw::execute("UPDATE dec_rb SET value = 1")
                            .run()
                            .on(tx)
                            .await?;
                        Ok::<_, Error>(())
                    },
                )
                .await
            })
        };
        (left.await.unwrap(), right.await.unwrap())
    })
    .await;
    assert!(left.is_ok(), "{left:?}");
    assert!(right.is_ok(), "{right:?}");
    assert_eq!(values(&db, "dec_rs").await, vec![2]);
    assert_eq!(values(&db, "dec_rb").await, vec![1]);
    raw::execute("DROP TABLE dec_rs, dec_rb")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// `Deadlocked` plainly, inside a savepoint, and the savepoint's recovery: two blocks take two
/// rows in opposite order; the victim's error is `Deadlock`, and when it handles the error at
/// its savepoint both blocks commit.
#[allow(
    clippy::tuple_array_conversions,
    reason = "the joined results are gathered into an array to iterate them"
)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deadlock_in_a_transaction_a_nested_savepoint_and_recovery() {
    let Some(db) = pg().await else { return };
    reset(&db, &["dec_d"]).await;
    raw::execute("INSERT INTO dec_d (value) VALUES (0), (0)")
        .run()
        .on(&db)
        .await
        .unwrap();

    for mode in ["plain", "nested", "recovered"] {
        let both = Arc::new(Barrier::new(2));
        let run = |first: i32, second: i32| {
            let (db, both) = (db.clone(), both.clone());
            tokio::task::spawn_local(async move {
                db.transaction(async |tx| {
                    raw::execute(&format!(
                        "UPDATE dec_d SET value = value + 1 WHERE id = {first}"
                    ))
                    .run()
                    .on(tx)
                    .await?;
                    tokio::time::timeout(Duration::from_secs(5), both.wait())
                        .await
                        .ok();
                    let step = format!("UPDATE dec_d SET value = value + 10 WHERE id = {second}");
                    match mode {
                        "plain" => {
                            raw::execute(&step).run().on(tx).await?;
                        }
                        "nested" => {
                            tx.transaction(async |sp| {
                                raw::execute(&step).run().on(sp).await?;
                                Ok::<_, Error>(())
                            })
                            .await?;
                        }
                        _ => {
                            let inner: Result<(), Error> = tx
                                .transaction(async |sp| {
                                    raw::execute(&step).run().on(sp).await?;
                                    Ok(())
                                })
                                .await;
                            if let Err(e) = inner {
                                assert!(matches!(e, Error::Deadlock), "{e:?}");
                                // Recovered: the outer block still works.
                                raw::execute("SELECT 1").run().on(tx).await?;
                            }
                        }
                    }
                    Ok::<_, Error>(())
                })
                .await
            })
        };
        let (a, b) = local(async {
            let (a, b) = (run(1, 2), run(2, 1));
            (a.await.unwrap(), b.await.unwrap())
        })
        .await;
        let results = [a, b];
        let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
        if mode == "recovered" {
            assert!(failed.is_empty(), "{results:?}");
        } else {
            assert_eq!(failed.len(), 1, "{mode}: {results:?}");
            assert!(matches!(failed[0], Error::Deadlock), "{mode}: {failed:?}");
            assert!(failed[0].is_retryable());
        }
        raw::execute("UPDATE dec_d SET value = 0")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    raw::execute("DROP TABLE dec_d")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// `LockWaitTimeout`, `QueryCanceled` by `statement_timeout` and by a cancel request, and an
/// interrupted (dropped) future.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lock_wait_timeout_query_canceled_and_interrupt() {
    let Some(db) = pg().await else { return };
    reset(&db, &["dec_l"]).await;
    raw::execute("INSERT INTO dec_l (value) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();

    let blocker = db.begin().await.unwrap();
    raw::execute("SELECT * FROM dec_l FOR UPDATE")
        .run()
        .on(&blocker)
        .await
        .unwrap();
    let waited: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().lock_timeout(Duration::from_millis(300)),
            async |tx| {
                raw::execute("SELECT * FROM dec_l FOR UPDATE")
                    .run()
                    .on(tx)
                    .await?;
                Ok(())
            },
        )
        .await;
    assert!(matches!(waited, Err(Error::LockTimeout)), "{waited:?}");
    blocker.rollback().await.unwrap();

    let slow: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().statement_timeout(Duration::from_millis(200)),
            async |tx| {
                raw::execute("SELECT pg_sleep(5)").run().on(tx).await?;
                Ok(())
            },
        )
        .await;
    assert!(
        matches!(slow, Err(Error::StatementTimeout { .. })),
        "{slow:?}"
    );

    // A cancel request (`pg_cancel_backend`) is the same class.
    let canceled: Result<(), Error> = db
        .transaction(async |tx| {
            let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()")
                .one()
                .on(tx)
                .await?
                .0;
            let killer = db.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(200)).await;
                raw::execute(&format!("SELECT pg_cancel_backend({pid})"))
                    .run()
                    .on(&killer)
                    .await
                    .unwrap();
            });
            raw::execute("SELECT pg_sleep(5)").run().on(tx).await?;
            Ok(())
        })
        .await;
    assert!(
        matches!(canceled, Err(Error::StatementTimeout { .. })),
        "{canceled:?}"
    );

    // An interrupt: the future is dropped mid-statement; nothing of the block is left.
    let interrupted = tokio::time::timeout(Duration::from_millis(200), async {
        db.transaction::<_, _, Error>(async |tx| {
            raw::execute("UPDATE dec_l SET value = 9")
                .run()
                .on(tx)
                .await?;
            raw::execute("SELECT pg_sleep(5)").run().on(tx).await?;
            Ok(())
        })
        .await
    })
    .await;
    assert!(interrupted.is_err(), "the block should still be running");
    let mut value = vec![];
    for _ in 0..40 {
        value = values(&db, "dec_l").await;
        if value == [1] {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(value, vec![1], "the interrupted block's write survived");
    raw::execute("DROP TABLE dec_l")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

/// SQLite: a failing statement inside a savepoint block rolls back to the savepoint and the
/// outer block commits what it did.
#[tokio::test]
async fn sqlite_nested_savepoint_is_recoverable() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE dec_q (id integer PRIMARY KEY, value integer UNIQUE)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.transaction::<_, _, Error>(async |tx| {
        raw::execute("INSERT INTO dec_q (value) VALUES (1)")
            .run()
            .on(tx)
            .await?;
        let inner: Result<(), Error> = tx
            .transaction(async |sp| {
                raw::execute("INSERT INTO dec_q (value) VALUES (2)")
                    .run()
                    .on(sp)
                    .await?;
                raw::execute("INSERT INTO dec_q (value) VALUES (1)")
                    .run()
                    .on(sp)
                    .await?;
                Ok(())
            })
            .await;
        assert!(matches!(inner, Err(Error::UniqueViolation(_))), "{inner:?}");
        raw::execute("INSERT INTO dec_q (value) VALUES (3)")
            .run()
            .on(tx)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    let rows: Vec<i32> = raw::query::<(i32,)>("SELECT value FROM dec_q ORDER BY value")
        .all()
        .on(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect();
    assert_eq!(rows, vec![1, 3]);
}
