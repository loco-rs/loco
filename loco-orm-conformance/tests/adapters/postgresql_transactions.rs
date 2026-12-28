//! `adapters/postgresql/transaction_test.rb` and `transaction_nested_test.rb`
//! (`db-error-classes`): serialization failures, deadlocks, lock timeouts and cancelled
//! queries, plain and inside a savepoint. Rails runs each side on a thread with its own
//! connection; these run each side as a task on a pool of several connections, with
//! barriers where Rails has latches. The tables are the scratch schema's `samples` and `bits`.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Lockable, Primary};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use tokio::sync::Barrier;

/// `Sample`: `samples (id, value)`.
#[model(table_name = "samples")]
pub struct Sample {
    #[primary_key]
    pub id: i32,
    pub value: i32,
}

/// `Bit`: `bits (id, value)`.
#[model(table_name = "bits")]
pub struct Bit {
    #[primary_key]
    pub id: i32,
    pub value: i32,
}

#[allow(
    clippy::future_not_send,
    reason = "runs on a `LocalSet` with `spawn_local`; the futures are deliberately not `Send`"
)]
async fn local<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::LocalSet::new().run_until(f).await
}

/// `setup`: `samples` and `bits`, each `(id, value integer)`, on a pool wide enough for
/// two transactions and a third session (`pg_cancel_backend`).
async fn setup() -> (Mig, Db) {
    let m = Mig::new().await;
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    let sep = if url.contains('?') { '&' } else { '?' };
    let url = format!(
        "{url}{sep}options=-c%20search_path%3Dmig_p{}",
        std::process::id()
    );
    let db = Db::connect_with(ConnectOptions::new(&url).max_connections(6))
        .await
        .unwrap_or_else(|e| panic!("pool: {e}"));
    for t in ["samples", "bits"] {
        run(
            &db,
            &format!("CREATE TABLE {t} (id serial PRIMARY KEY, value integer)"),
        )
        .await;
    }
    (m, db)
}

async fn run(db: &impl Primary, sql: &str) {
    raw::execute(sql)
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn sum(tx: &impl Executor) -> i64 {
    raw::query::<(i64,)>("SELECT COALESCE(SUM(value), 0)::bigint FROM samples")
        .one()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("sum: {e}"))
        .0
}

/// `Model.pluck(:value)`.
async fn values(db: &Db, table: &str) -> Vec<i32> {
    raw::query::<(i32,)>(&format!("SELECT value FROM {table} ORDER BY id"))
        .all()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("pluck: {e}"))
        .into_iter()
        .map(|r| r.0)
        .collect()
}

/// What the `assert_raises` block raised: the one side that failed, or `Ok` when none did.
fn raised(results: [Result<()>; 2]) -> Result<()> {
    let mut failed: Vec<Error> = results.into_iter().filter_map(Result::err).collect();
    match failed.len() {
        0 => Ok(()),
        _ => Err(failed.remove(0)),
    }
}

/// `make_parent_transaction_dirty`: `Bit.take`.
async fn dirty(tx: &impl Primary) {
    run(tx, "SELECT * FROM bits LIMIT 1").await;
}

// ---- serialization failure ------------------------------------------------------------

/// `assert_current_transaction_is_savepoint_transaction`: another error than the one the test expects when it is none.
fn savepoint(name: &str) -> Result<()> {
    if name == "active_record_1" {
        return Ok(());
    }
    Err(Error::Configuration(format!("not in a savepoint: {name}")))
}

async fn skew_body(tx: &impl Primary, before: &Barrier, after: &Barrier) -> Result<()> {
    before.wait().await;
    let total = Sample::query().sum(Sample::value).on(tx).await?;
    let value = i32::try_from(total.unwrap_or(0)).unwrap();
    Sample::new()
        .set(Sample::value, value)
        .create()
        .on(tx)
        .await?;
    after.wait().await;
    Ok(())
}

/// `Sample.transaction(isolation: :serializable) { Sample.create value: Sample.sum(:value) }`,
/// in a `requires_new` savepoint after dirtying the parent when `nested`.
async fn write_skew(db: Db, before: Arc<Barrier>, after: Arc<Barrier>, nested: bool) -> Result<()> {
    db.transaction_with(
        TxOptions::new().isolation(Isolation::Serializable),
        async |tx| {
            if nested {
                dirty(tx).await;
                tx.transaction(async |sp| {
                    savepoint(&sp.savepoint_name())?;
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
    clippy::future_not_send,
    clippy::tuple_array_conversions,
    reason = "runs on a `LocalSet` with `spawn_local`; the futures are deliberately not `Send`; `a` and `b` are the two thread results, named separately above"
)]
async fn serialization(db: &Db, nested: bool) -> Result<()> {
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
        (a.await.unwrap_or(Ok(())), b.await.unwrap_or(Ok(())))
    })
    .await;
    raised([a, b])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction__test_raises_serializationfailure_when_a_serialization_failure_occurs(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    check_err("L39", &serialization(&db, false).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction_nested__test_unserializable_transaction_raises_serializationfailure_inside_nested_savepointtransaction(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    check_err("L48", &serialization(&db, true).await);
}

// ---- deadlock -------------------------------------------------------------------------

/// `lock.lock!; barrier.wait; then.update value: value`.
async fn cross(
    tx: &(impl Primary + Lockable),
    lock: &Sample,
    then: &Sample,
    value: i32,
    barrier: &Barrier,
) -> Result<()> {
    lock.lock().on(tx).await?;
    barrier.wait().await;
    then.change()
        .set(Sample::value, value)
        .update()
        .on(tx)
        .await?;
    Ok(())
}

/// `s1 = Sample.create value: 1`, `s2 = Sample.create value: 2`.
async fn two_rows(db: &Db) -> (Sample, Sample) {
    let create = |value: i32| Sample::new().set(Sample::value, value).create().on(db);
    let first = create(1).await.unwrap_or_else(|e| panic!("s1: {e}"));
    let second = create(2).await.unwrap_or_else(|e| panic!("s2: {e}"));
    (first, second)
}

#[allow(
    clippy::future_not_send,
    clippy::tuple_array_conversions,
    reason = "runs on a `LocalSet` with `spawn_local`; the futures are deliberately not `Send`; `a` and `b` are the two thread results, named separately above"
)]
async fn deadlock(db: &Db, nested: bool) -> (Result<()>, Vec<i32>) {
    let (s1, s2) = two_rows(db).await;
    let connections = Arc::new(Mutex::new(Vec::new()));
    let barrier = Arc::new(Barrier::new(2));
    let side = |lock: &Sample, then: &Sample, value: i32| {
        let (db, barrier, lock, then) = (db.clone(), barrier.clone(), lock.clone(), then.clone());
        let connections = connections.clone();
        tokio::task::spawn_local(async move {
            db.transaction(async |tx| {
                // `connections.add Sample.lease_connection`
                let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()").one().on(tx).await?;
                connections
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(pid);
                if nested {
                    dirty(tx).await;
                    tx.transaction(async |sp| {
                        savepoint(&sp.savepoint_name())?;
                        cross(sp, &lock, &then, value, &barrier).await?;
                        Ok::<_, Error>(())
                    })
                    .await
                } else {
                    cross(tx, &lock, &then, value, &barrier).await
                }
            })
            .await
        })
    };
    let (a, b) = local(async {
        let (a, b) = (side(&s1, &s2, 1), side(&s2, &s1, 2));
        (a.await.unwrap_or(Ok(())), b.await.unwrap_or(Ok(())))
    })
    .await;
    let connections = std::mem::take(
        &mut *connections
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    (raised([a, b]), connections)
}

/// `assert connections.all?(&:active?)`: the server still has the session of both sides.
async fn alive(db: &Db, connections: &[i32]) -> bool {
    let (sessions,): (i64,) =
        raw::query("SELECT count(*) FROM pg_stat_activity WHERE pid = $1 OR pid = $2")
            .bind(connections[0])
            .bind(connections[1])
            .one()
            .on(db)
            .await
            .unwrap_or_else(|e| panic!("pg_stat_activity: {e}"));
    sessions == 2
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction__test_raises_deadlocked_when_a_deadlock_is_encountered()
{
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    let (raised, connections) = deadlock(&db, false).await;
    check_err("L70", &raised);
    check("L96", &alive(&db, &connections).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction_nested__test_deadlock_raises_deadlocked_inside_nested_savepointtransaction(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    let (raised, connections) = deadlock(&db, true).await;
    check_err("L128", &raised);
    check("L162", &alive(&db, &connections).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction_nested__test_deadlock_inside_nested_savepointtransaction_is_recoverable(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    let (s1, s2) = two_rows(&db).await;
    let barrier = Arc::new(Barrier::new(2));
    let deadlocks = Arc::new(AtomicU32::new(0));
    let side = |lock: &Sample, then: &Sample, value: i32| {
        let (lock, then) = (lock.clone(), then.clone());
        let (db, barrier, deadlocks) = (db.clone(), barrier.clone(), deadlocks.clone());
        tokio::task::spawn_local(async move {
            db.transaction(async |tx| {
                dirty(tx).await;
                // `rescue ActiveRecord::Deadlocked; deadlocks += 1`
                let inner: Result<()> = tx
                    .transaction(async |sp| {
                        savepoint(&sp.savepoint_name())?;
                        cross(sp, &lock, &then, value, &barrier).await?;
                        Ok::<_, Error>(())
                    })
                    .await;
                if matches!(inner, Err(Error::Deadlock)) {
                    deadlocks.fetch_add(1, Ordering::SeqCst);
                }
                then.change().set(Sample::value, 10).update().on(tx).await?;
                Ok::<_, Error>(())
            })
            .await
        })
    };
    let (a, b) = local(async {
        let (a, b) = (side(&s1, &s2, 4), side(&s2, &s1, 3));
        (a.await.unwrap_or(Ok(())), b.await.unwrap_or(Ok(())))
    })
    .await;
    a.unwrap_or_else(|e| panic!("left: {e}"));
    b.unwrap_or_else(|e| panic!("right: {e}"));
    check("L209", &deadlocks.load(Ordering::SeqCst));
    check("L210", &values(&db, "samples").await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction_nested__test_serializationfailure_inside_nested_savepointtransaction_is_recoverable(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    let one = Sample::new().set(Sample::value, 1).create().on(&db).await;
    one.unwrap_or_else(|e| panic!("sample: {e}"));
    let start_right = Arc::new(Barrier::new(2));
    let commit_left = Arc::new(Barrier::new(2));
    let finish_right = Arc::new(Barrier::new(2));
    let seen: Arc<Mutex<Option<Result<()>>>> = Arc::new(Mutex::new(None));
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
                    Sample::query()
                        .all_rows()
                        .change()
                        .set(Sample::value, 2)
                        .update_all()
                        .on(tx)
                        .await?;
                    s.wait().await;
                    c.wait().await;
                    Ok::<_, Error>(())
                },
            )
            .await
            .unwrap_or_else(|e| panic!("left: {e}"));
            f.wait().await;
        });
        start_right.wait().await;
        let seen2 = seen.clone();
        db.transaction_with(
            TxOptions::new().isolation(Isolation::Serializable),
            async |tx| {
                dirty(tx).await;
                let inner: Result<()> = tx
                    .transaction(async |sp| {
                        savepoint(&sp.savepoint_name())?;
                        Sample::new().set(Sample::value, 3).create().on(sp).await?;
                        commit_left.wait().await;
                        finish_right.wait().await;
                        Sample::query()
                            .all_rows()
                            .change()
                            .set(Sample::value, 4)
                            .update_all()
                            .on(sp)
                            .await?;
                        Ok(())
                    })
                    .await;
                *seen2
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(inner);
                Bit::new().set(Bit::value, 1).create().on(tx).await?;
                Ok::<_, Error>(())
            },
        )
        .await
        .unwrap_or_else(|e| panic!("right: {e}"));
        left.await.unwrap_or_default();
    }))
    .await;
    let inner = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
        .unwrap_or(Ok(()));
    check_err("L106", &inner);
    let samples = Sample::query().pluck(Sample::value).on(&db).await;
    check("L121", &samples.unwrap());
    let bits = Bit::query().pluck(Bit::value).on(&db).await;
    check("L122", &bits.unwrap());
}

// ---- lock timeout and cancelled queries -------------------------------------------------

/// A second session holds the row (`Sample.lock.find`); this one runs `setup_sql` and waits
/// for it. `cancel` also has a third session `pg_cancel_backend` the waiting one.
#[allow(
    clippy::future_not_send,
    reason = "runs on a `LocalSet` with `spawn_local`; the futures are deliberately not `Send`"
)]
async fn blocked(db: &Db, setup_sql: Option<&'static str>, cancel: bool) -> Result<()> {
    run(db, "INSERT INTO samples (id, value) VALUES (1, 1)").await;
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
        let canceller = cancel.then(|| {
            let admin = db.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(Duration::from_millis(500)).await;
                raw::query::<(bool,)>(
                    "SELECT pg_cancel_backend(pid) FROM pg_stat_activity \
                     WHERE query LIKE '%FOR UPDATE' AND state = 'active' AND pid <> pg_backend_pid()",
                )
                .all().on(&admin)
                .await
                .ok();
            })
        });
        let out: Result<()> = db
            .transaction(async |tx| {
                if let Some(sql) = setup_sql {
                    run(tx, sql).await;
                }
                Sample::filter(Sample::id.eq(1)).lock().one().on(tx).await?;
                Ok(())
            })
            .await;
        if let Some(c) = canceller {
            c.await.unwrap_or_default();
        }
        done.wait().await;
        (holder.await.unwrap_or(Ok(())), out)
    }))
    .await;
    holder?;
    waiter
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction__test_raises_lockwaittimeout_when_lock_wait_timeout_exceeded(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    check_err(
        "L101",
        &Box::pin(blocked(&db, Some("SET LOCAL lock_timeout = 1"), false)).await,
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction__test_raises_querycanceled_when_statement_timeout_exceeded(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    check_err(
        "L129",
        &Box::pin(blocked(&db, Some("SET LOCAL statement_timeout = 1"), false)).await,
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction__test_raises_querycanceled_when_canceling_statement_due_to_user_request(
) {
    if rails_skipped() {
        return;
    }
    let (_m, db) = setup().await;
    check_err("L157", &Box::pin(blocked(&db, None, true)).await);
}

/// `thread.raise Interrupt` stops a thread that waits for the server. The counterpart is a task that
/// is aborted (a request whose client has gone): it ends at once, and the statement ends on the server.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adapters__postgresql__transaction__test_raises_interrupt_when_canceling_statement_via_interrupt(
) {
    if rails_skipped() {
        return;
    }
    const RUNNING: &str = "SELECT count(*) FROM pg_stat_activity WHERE state = 'active' \
        AND pid <> pg_backend_pid() AND query LIKE '%/* interrupted */%'";
    let (_m, db) = setup().await;
    let running = || async {
        let (n,): (i64,) = raw::query(RUNNING).one().on(&db).await.unwrap();
        n
    };
    let start = std::time::Instant::now();
    let pool = db.clone();
    let sleeper = tokio::spawn(async move {
        pool.transaction(async |tx| {
            raw::execute("SELECT pg_sleep(10) /* interrupted */")
                .run()
                .on(tx)
                .await?;
            Ok::<_, Error>(())
        })
        .await
    });
    let mut started = false;
    while !started && start.elapsed() < Duration::from_secs(4) {
        tokio::time::sleep(Duration::from_millis(10)).await;
        started = running().await > 0;
    }
    sleeper.abort();
    let stopped = sleeper.await;
    check_held(
        "L201",
        &["assert_instance_of"],
        started && stopped.is_err_and(|e| e.is_cancelled()),
    );
    while running().await > 0 && start.elapsed() < Duration::from_secs(9) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    check_held(
        "L202",
        &["assert_operator"],
        start.elapsed() < Duration::from_secs(5),
    );
}
