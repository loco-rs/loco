//! Database error classes: Rails' `SerializationFailure`, `Deadlocked`,
//! `LockWaitTimeout` and `QueryCanceled`, plain and inside a nested savepoint
//! (`adapters/postgresql/transaction_test.rb`, `transaction_nested_test.rb`).
//! PostgreSQL runs when `ORM_PG_URL` is set; SQLite has no row locks, so its test checks the
//! one class it shares (a busy database is `StatementTimeout`, as in Rails) and that the others are not raised.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::scratch;
use std::sync::Arc;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, Lockable, Primary};
use tokio::sync::Barrier;

#[model(table_name = "dec_samples")]
pub struct Sample {
    #[primary_key]
    pub id: i32,
    pub value: i32,
}

#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn local<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::LocalSet::new().run_until(f).await
}

async fn setup(db: &Db) {
    for t in ["dec_samples", "dec_bits"] {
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

async fn sum(tx: &impl Executor) -> i64 {
    raw::query::<(i64,)>("SELECT COALESCE(SUM(value), 0)::bigint FROM dec_samples")
        .one()
        .on(tx)
        .await
        .unwrap()
        .0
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

/// `Sample.transaction(isolation: :serializable) { Sample.create value: Sample.sum(:value) }`
/// in two sessions that both read before either writes. `nested` runs the write in a
/// `requires_new` savepoint, after dirtying the parent (`make_parent_transaction_dirty`).
async fn write_skew(db: Db, before: Arc<Barrier>, after: Arc<Barrier>, nested: bool) -> Result<()> {
    db.transaction_with(
        TxOptions::new().isolation(Isolation::Serializable),
        async |tx| {
            if nested {
                raw::execute("INSERT INTO dec_bits (value) VALUES (0)")
                    .run()
                    .on(tx)
                    .await?;
                tx.transaction(async |sp| {
                    skew_body(sp, &before, &after).await?;
                    Ok::<_, Error>(())
                })
                .await
            } else {
                skew_body(tx, &before, &after).await
            }
        },
    )
    .await
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the test values are small and in range"
)]
async fn skew_body(tx: &impl Primary, before: &Barrier, after: &Barrier) -> Result<()> {
    before.wait().await;
    let total = sum(tx).await;
    raw::execute("INSERT INTO dec_samples (value) VALUES ($1)")
        .bind(total as i32)
        .run()
        .on(tx)
        .await?;
    after.wait().await;
    Ok(())
}

#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
#[allow(
    clippy::tuple_array_conversions,
    reason = "the joined results are gathered into an array to iterate them"
)]
async fn serialization(db: &Db, nested: bool) {
    setup(db).await;
    let before = Arc::new(Barrier::new(2));
    let after = Arc::new(Barrier::new(2));
    let (a, b) = local(async {
        let a = tokio::task::spawn_local(write_skew(
            db.clone(),
            before.clone(),
            after.clone(),
            nested,
        ));
        let b = tokio::task::spawn_local(write_skew(db.clone(), before, after, nested));
        (a.await.unwrap(), b.await.unwrap())
    })
    .await;
    let results = [a, b];
    let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    assert_eq!(failed.len(), 1, "{results:?}");
    assert!(
        matches!(failed[0], Error::SerializationFailure),
        "{failed:?}"
    );
    assert!(failed[0].is_retryable());
    assert_eq!(values(db, "dec_samples").await.len(), 1);
}

#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
#[allow(
    clippy::tuple_array_conversions,
    reason = "the joined results are gathered into an array to iterate them"
)]
async fn deadlock(db: &Db, nested: bool) {
    setup(db).await;
    raw::execute("INSERT INTO dec_samples (id, value) VALUES (1, 1), (2, 2)")
        .run()
        .on(db)
        .await
        .unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let run = |lock: i32, then: i32| {
        let (db, barrier) = (db.clone(), barrier.clone());
        tokio::task::spawn_local(async move {
            db.transaction(async |tx| {
                if nested {
                    raw::execute("INSERT INTO dec_bits (value) VALUES (0)")
                        .run()
                        .on(tx)
                        .await?;
                    tx.transaction(async |sp| {
                        cross(sp, lock, then, &barrier).await?;
                        Ok::<_, Error>(())
                    })
                    .await
                } else {
                    cross(tx, lock, then, &barrier).await
                }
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
    assert_eq!(failed.len(), 1, "{results:?}");
    assert!(matches!(failed[0], Error::Deadlock), "{failed:?}");
    assert!(failed[0].is_retryable());
    // Both connections are alive afterwards.
    assert_eq!(values(db, "dec_samples").await.len(), 2);
}

async fn cross(
    tx: &(impl Primary + Lockable),
    lock: i32,
    then: i32,
    barrier: &Barrier,
) -> Result<()> {
    Sample::filter(Sample::id.eq(lock))
        .lock()
        .one()
        .on(tx)
        .await?;
    barrier.wait().await;
    Sample::filter(Sample::id.eq(then))
        .change()
        .set(Sample::value, 7)
        .update_all()
        .on(tx)
        .await?;
    Ok(())
}

/// A second session holds the row; this one waits for it under `setup` and fails with `want`.
#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn blocked(db: &Db, setup_sql: &'static str, want: fn(&Error) -> bool) {
    setup_table(db).await;
    let held = Arc::new(Barrier::new(2));
    let done = Arc::new(Barrier::new(2));
    let (holder, waiter) = Box::pin(local(async {
        let (h1, h2) = (held.clone(), done.clone());
        let dbh = db.clone();
        let holder = tokio::task::spawn_local(async move {
            dbh.transaction(async |tx| {
                Sample::filter(Sample::id.eq(1)).lock().one().on(tx).await?;
                h1.wait().await;
                h2.wait().await;
                Ok::<_, Error>(())
            })
            .await
        });
        held.wait().await;
        let out: Result<()> = db
            .transaction(async |tx| {
                raw::execute(setup_sql).run().on(tx).await?;
                Sample::filter(Sample::id.eq(1)).lock().one().on(tx).await?;
                Ok(())
            })
            .await;
        done.wait().await;
        (holder.await.unwrap(), out)
    }))
    .await;
    holder.unwrap();
    let err = waiter.unwrap_err();
    assert!(want(&err), "{err:?}");
}

async fn setup_table(db: &Db) {
    setup(db).await;
    raw::execute("INSERT INTO dec_samples (id, value) VALUES (1, 1)")
        .run()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("db_error_classes: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(6))
        .await
        .unwrap();

    // transaction_test.rb: serialization failure, deadlock, lock wait timeout.
    serialization(&db, false).await;
    deadlock(&db, false).await;
    Box::pin(blocked(&db, "SET LOCAL lock_timeout = 1", |e| {
        matches!(e, Error::LockTimeout) && e.is_retryable()
    }))
    .await;
    // A statement timeout that fires while waiting on the lock is a cancelled query: not the
    // lock timeout, and not retried blindly.
    Box::pin(blocked(&db, "SET LOCAL statement_timeout = 1", |e| {
        matches!(e, Error::StatementTimeout { .. }) && !e.is_retryable()
    }))
    .await;

    // User cancel: `pg_cancel_backend` of a session waiting on the lock.
    setup_table(&db).await;
    let admin = db.clone();
    let held = Arc::new(Barrier::new(2));
    let done = Arc::new(Barrier::new(2));
    let (holder, waiter) = Box::pin(local(async {
        let (h1, h2, dbh) = (held.clone(), done.clone(), db.clone());
        let holder = tokio::task::spawn_local(async move {
            dbh.transaction(async |tx| {
                Sample::filter(Sample::id.eq(1)).lock().one().on(tx).await?;
                h1.wait().await;
                h2.wait().await;
                Ok::<_, Error>(())
            })
            .await
        });
        held.wait().await;
        let canceller = tokio::task::spawn_local(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            raw::query::<(bool,)>(
                "SELECT pg_cancel_backend(pid) FROM pg_stat_activity \
                 WHERE query LIKE '%FOR UPDATE' AND state = 'active' AND pid <> pg_backend_pid()",
            )
            .all()
            .on(&admin)
            .await
            .unwrap();
        });
        let out: Result<()> = db
            .transaction(async |tx| {
                Sample::filter(Sample::id.eq(1)).lock().one().on(tx).await?;
                Ok(())
            })
            .await;
        canceller.await.unwrap();
        done.wait().await;
        (holder.await.unwrap(), out)
    }))
    .await;
    holder.unwrap();
    assert!(
        matches!(waiter.unwrap_err(), Error::StatementTimeout { .. }),
        "user cancel"
    );

    // transaction_nested_test.rb: the same classes through a savepoint.
    serialization(&db, true).await;
    deadlock(&db, true).await;

    // A serialization failure inside a savepoint is recoverable: the savepoint rolls back,
    // the parent goes on and commits its own work.
    setup(&db).await;
    raw::execute("INSERT INTO dec_samples (value) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let start_right = Arc::new(Barrier::new(2));
    let commit_left = Arc::new(Barrier::new(2));
    let finish_right = Arc::new(Barrier::new(2));
    Box::pin(local(async {
        let (s, c, f, dbl) = (
            start_right.clone(),
            commit_left.clone(),
            finish_right.clone(),
            db.clone(),
        );
        let left = tokio::task::spawn_local(async move {
            dbl.transaction_with(
                TxOptions::new().isolation(Isolation::Serializable),
                async |tx| {
                    raw::execute("UPDATE dec_samples SET value = 2")
                        .run()
                        .on(tx)
                        .await?;
                    s.wait().await;
                    c.wait().await;
                    Ok::<_, Error>(())
                },
            )
            .await
            .unwrap();
            f.wait().await;
        });
        start_right.wait().await;
        let seen = Arc::new(std::sync::Mutex::new(None));
        let seen2 = seen.clone();
        db.transaction_with(
            TxOptions::new().isolation(Isolation::Serializable),
            async |tx| {
                raw::execute("INSERT INTO dec_bits (value) VALUES (0)")
                    .run()
                    .on(tx)
                    .await?;
                let inner: Result<()> = tx
                    .transaction(async |sp| {
                        raw::execute("INSERT INTO dec_samples (value) VALUES (3)")
                            .run()
                            .on(sp)
                            .await?;
                        commit_left.wait().await;
                        finish_right.wait().await;
                        raw::execute("UPDATE dec_samples SET value = 4")
                            .run()
                            .on(sp)
                            .await?;
                        Ok(())
                    })
                    .await;
                *seen2.lock().unwrap() = Some(inner);
                raw::execute("UPDATE dec_bits SET value = 1")
                    .run()
                    .on(tx)
                    .await?;
                Ok::<_, Error>(())
            },
        )
        .await
        .unwrap();
        left.await.unwrap();
        let inner = seen.lock().unwrap().take().unwrap();
        assert!(
            matches!(inner, Err(Error::SerializationFailure)),
            "{inner:?}"
        );
    }))
    .await;
    assert_eq!(values(&db, "dec_samples").await, vec![2]);
    assert_eq!(values(&db, "dec_bits").await, vec![1]);

    for t in ["dec_samples", "dec_bits"] {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn sqlite() {
    // SQLite has no row locks, no serializable conflicts and no deadlocks between statements.
    // What it shares is the busy database: a second writer that cannot get the lock in time
    // is `StatementTimeout`, as Rails maps `SQLite3::BusyException`.
    let dir = scratch::path(format!("dec_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(2))
        .await
        .unwrap();
    raw::execute("CREATE TABLE dec_samples (id INTEGER PRIMARY KEY, value INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let held = Arc::new(Barrier::new(2));
    let done = Arc::new(Barrier::new(2));
    let (h1, h2, dbh) = (held.clone(), done.clone(), db.clone());
    let holder = tokio::spawn(async move {
        dbh.transaction(async |tx| {
            raw::execute("INSERT INTO dec_samples (value) VALUES (1)")
                .run()
                .on(tx)
                .await?;
            h1.wait().await;
            h2.wait().await;
            Ok::<_, Error>(())
        })
        .await
    });
    held.wait().await;
    let out = tokio::time::timeout(
        Duration::from_secs(10),
        raw::execute("INSERT INTO dec_samples (value) VALUES (2)")
            .run()
            .on(&db),
    )
    .await
    .expect("hung");
    done.wait().await;
    holder.await.unwrap().unwrap();
    // The writer either waited its turn (the busy timeout is long) or was refused as a lock
    // timeout; it is never any other class.
    if let Err(e) = out {
        assert!(matches!(e, Error::StatementTimeout { .. }), "{e:?}");
        assert!(!e.is_retryable());
    }
    let _ = std::fs::remove_file(dir);
}

/// PostgreSQL refuses a value of another type than the column's: the error says what to write.
#[tokio::test]
async fn a_bound_value_of_another_type_says_how_to_cast_it() {
    let Some(db) = crate::common::pg("dec_bound").await else {
        return;
    };
    setup(&db).await;
    let advice = "A bound value has the type it has in Rust: bind one of the column's type, or cast it in the SQL, \
                  as in `CAST(? AS text)`";
    let compared = Sample::filter(raw::condition("CAST(value AS text) = ?").bind(0_i64))
        .all()
        .on(&db)
        .await
        .unwrap_err();
    assert_eq!(
        compared.to_string(),
        format!("database error: operator does not exist: text = bigint. {advice}")
    );
    let row = |value| {
        raw::insert_values("dec_samples")
            .columns(["value"])
            .row([value])
    };
    let inserted = row(raw::InsertValue::bound("1"))
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(inserted.to_string().ends_with(advice), "{inserted}");
    // Both ways out, and an untyped literal.
    Sample::filter(raw::condition("CAST(value AS text) = CAST(? AS text)").bind(0_i64))
        .all()
        .on(&db)
        .await
        .unwrap();
    let one = format!("'{}'", raw::quoting::quote_string("1"));
    row(raw::InsertValue::literal(one))
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(values(&db, "dec_samples").await, [1]);
    // A statement with no value has nothing to cast.
    let plain = Sample::filter(raw::condition("CAST(value AS text) = 0"))
        .all()
        .on(&db)
        .await
        .unwrap_err();
    assert!(!plain.to_string().contains("bound value"), "{plain}");
}
