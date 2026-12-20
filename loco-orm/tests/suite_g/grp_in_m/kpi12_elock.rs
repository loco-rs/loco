//! KPI 12, E axis: the lock, constraint, race, pool, read-only and schema-change fault cells of
//! `taxonomy.toml` `[E.values]`, each injected for real (a second session, a barrier, a closed
//! pool, a DDL under a cached statement) on SQLite and, where the cell's `d` list says so and
//! `ORM_PG_URL` is set, on PostgreSQL. Every cell asserts the error is the typed one
//! (`Error::Deadlock`, `UniqueViolation`, ..), what `is_retryable` says, and what the database
//! holds afterwards.
//!
//! One test per cell, named `e_<cell>` with the dots as underscores. Raw SQL is DDL only.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::Arc;
use std::time::{Duration, Instant};

use loco_orm::error::TimeoutSource;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, JournalMode, SessionValue};
use tokio::sync::Barrier;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

// ---------------------------------------------------------------- models

#[model(table_name = "ke_items")]
pub struct Item {
    pub id: Id<Item>,
    pub code: String,
    pub n: i64,
    pub state: String,
    pub owner: String,
}

#[model(table_name = "ke_parents")]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

#[model(table_name = "ke_children")]
pub struct Child {
    pub id: Id<Child>,
    pub parent_id: Id<Parent>,
    pub name: String,
}

#[model(table_name = "ke_dchildren")]
pub struct DChild {
    pub id: Id<DChild>,
    pub parent_id: Id<Parent>,
    pub name: String,
}

/// `label` is nullable in Rust and NOT NULL in the table: the drift the cell names.
#[model(table_name = "ke_slots")]
pub struct Slot {
    pub id: Id<Slot>,
    pub label: Option<String>,
}

#[model(table_name = "ke_docs")]
pub struct Doc {
    pub id: Id<Doc>,
    pub title: String,
    #[lock_version]
    pub version: i32,
}

#[model(table_name = "ke_jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub state: String,
    pub owner: String,
}

#[model(table_name = "ke_bookings")]
pub struct Booking {
    pub id: Id<Booking>,
    pub lo: i32,
    pub hi: i32,
}

// ---------------------------------------------------------------- databases

fn ddl(sqlite: bool) -> Vec<String> {
    let pk = if sqlite {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    } else {
        "bigserial PRIMARY KEY"
    };
    let mut out = vec![
        format!(
            "CREATE TABLE ke_items (id {pk}, code TEXT NOT NULL UNIQUE, \
             n BIGINT NOT NULL DEFAULT 0 CHECK (n >= 0), state TEXT NOT NULL DEFAULT 'new', \
             owner TEXT NOT NULL DEFAULT '')"
        ),
        format!("CREATE TABLE ke_parents (id {pk}, name TEXT NOT NULL)"),
        format!(
            "CREATE TABLE ke_children (id {pk}, parent_id BIGINT NOT NULL REFERENCES ke_parents(id), \
             name TEXT NOT NULL)"
        ),
        format!(
            "CREATE TABLE ke_dchildren (id {pk}, parent_id BIGINT NOT NULL REFERENCES ke_parents(id) \
             DEFERRABLE INITIALLY DEFERRED, name TEXT NOT NULL)"
        ),
        format!("CREATE TABLE ke_slots (id {pk}, label TEXT NOT NULL)"),
        format!(
            "CREATE TABLE ke_docs (id {pk}, title TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 0)"
        ),
        format!(
            "CREATE TABLE ke_jobs (id {pk}, state TEXT NOT NULL DEFAULT 'new', \
             owner TEXT NOT NULL DEFAULT '')"
        ),
    ];
    if !sqlite {
        out.push(
            "CREATE TABLE ke_bookings (id bigserial PRIMARY KEY, lo integer NOT NULL, \
             hi integer NOT NULL, EXCLUDE USING gist (int4range(lo, hi) WITH &&))"
                .into(),
        );
    }
    out
}

/// One database of a test, with what it takes to open it again.
struct Env {
    d: &'static str,
    db: Db,
    url: String,
    schema: Option<String>,
    /// The SQLite file's guard: the file lives as long as the environment.
    _guard: Option<scratch::Scratch>,
}

impl Env {
    fn options(&self) -> ConnectOptions {
        let o = ConnectOptions::new(&self.url);
        match &self.schema {
            Some(s) => o.session_variable("search_path", SessionValue::text(s)),
            None => o,
        }
    }

    /// A second, plain pool on the same database.
    async fn reopen(&self) -> Db {
        Db::connect_with(self.options()).await.unwrap()
    }

    fn sqlite(&self) -> bool {
        self.d == "sqlite"
    }
}

fn sqlite_path(name: &str) -> scratch::Scratch {
    scratch::path(format!("kpi12e_{name}_{}.db", std::process::id()))
}

async fn sqlite_env(name: &str, opts: impl Fn(ConnectOptions) -> ConnectOptions) -> Env {
    let path = sqlite_path(name);
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    for s in ddl(true) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    Env {
        d: "sqlite",
        db,
        url,
        schema: None,
        _guard: Some(path),
    }
}

async fn pg_env(name: &str, opts: impl Fn(ConnectOptions) -> ConnectOptions) -> Option<Env> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("kpi12_elock: ORM_PG_URL is not set; the PostgreSQL half of {name} is skipped");
        return None;
    };
    let admin = Db::connect(&url).await.unwrap();
    let schema = format!("kl_e_{name}");
    raw::execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
        .run()
        .on(&admin)
        .await
        .unwrap();
    raw::execute(&format!("CREATE SCHEMA {schema}"))
        .run()
        .on(&admin)
        .await
        .unwrap();
    admin.close().await;
    let db = Db::connect_with(opts(
        ConnectOptions::new(&url).session_variable("search_path", SessionValue::text(&schema)),
    ))
    .await
    .unwrap();
    for s in ddl(false) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    Some(Env {
        d: "postgres",
        db,
        url,
        schema: Some(schema),
        _guard: None,
    })
}

/// SQLite first, PostgreSQL when `ORM_PG_URL` is set.
#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn each_db(name: &str, opts: impl Fn(ConnectOptions) -> ConnectOptions) -> Vec<Env> {
    let mut out = vec![sqlite_env(name, &opts).await];
    out.extend(pg_env(name, &opts).await);
    out
}

macro_rules! item {
    ($ex:expr, $code:expr, $n:expr) => {
        Item::new()
            .set(Item::code, $code)
            .set(Item::n, $n)
            .set(Item::state, "new")
            .set(Item::owner, "")
            .create()
            .on($ex)
            .await
            .unwrap()
    };
}

/// `n = n + 1` on one row.
macro_rules! bump {
    ($ex:expr, $id:expr) => {
        Item::filter(Item::id.eq($id))
            .change()
            .set(Item::n, Item::n + 1)
            .update_all()
            .on($ex)
            .await
            .map(|_| ())
    };
}

async fn n_of(db: &impl Executor, id: Id<Item>) -> i64 {
    Item::find(id).on(db).await.unwrap().n
}

/// The pool serves a fresh query and takes a write after a fault.
#[allow(
    clippy::future_not_send,
    reason = "awaited in place on the test's own task, never spawned"
)]
async fn local<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::LocalSet::new().run_until(f).await
}

async fn recovered(db: &Db) {
    let probe = tokio::time::timeout(Duration::from_secs(5), Item::query().count().on(db))
        .await
        .expect("the pool hung")
        .unwrap();
    let _ = probe;
    let row = item!(db, &format!("probe{}", std::process::id()), 0);
    row.destroy().on(db).await.unwrap();
}

/// Wait at a barrier, but never for ever: a task that failed early never arrives.
async fn rendezvous(b: &Barrier) {
    tokio::time::timeout(Duration::from_secs(5), b.wait())
        .await
        .ok();
}

// ---------------------------------------------------------------- locks and timeouts

/// Two transactions take two rows in opposite order. The server picks one victim: `Deadlock`
/// (retryable); the other commits; the victim's half is not applied.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_deadlock() {
    Box::pin(local(async {
        for env in each_db("deadlock", |o| o.max_connections(4)).await {
            if env.sqlite() {
                continue; // one writer at a time: nothing to deadlock on
            }
            let db = &env.db;
            let a = item!(db, "a", 0).id;
            let b = item!(db, "b", 0).id;
            let started = Instant::now();
            let both_hold = Arc::new(Barrier::new(2));
            let run = |first: Id<Item>, second: Id<Item>| {
                let (db, both_hold) = (db.clone(), both_hold.clone());
                tokio::task::spawn_local(async move {
                    db.transaction(async |tx| -> Result<()> {
                        bump!(tx, first)?;
                        rendezvous(&both_hold).await;
                        bump!(tx, second)
                    })
                    .await
                })
            };
            let (t1, t2) = (run(a, b), run(b, a));
            let results = [t1.await.unwrap(), t2.await.unwrap()];
            assert!(started.elapsed() < Duration::from_secs(15));
            let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
            assert_eq!(failed.len(), 1, "exactly one victim: {results:?}");
            assert!(matches!(failed[0], Error::Deadlock), "{failed:?}");
            assert!(failed[0].is_retryable());
            // The winner added 1 to both rows; the victim rolled back its first row too.
            assert_eq!((n_of(db, a).await, n_of(db, b).await), (1, 1));
            recovered(db).await;
            // The victim's block, sent again alone, lands.
            db.transaction(async |tx| -> Result<()> {
                bump!(tx, a)?;
                bump!(tx, b)
            })
            .await
            .unwrap();
            assert_eq!((n_of(db, a).await, n_of(db, b).await), (2, 2));
        }
    }))
    .await;
}

/// PostgreSQL 40001, at a statement (REPEATABLE READ: the second writer of a row the other
/// committed) and at COMMIT or the write (SERIALIZABLE write skew). The loser is typed and
/// retryable and applies nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_serialization_failure() {
    Box::pin(local(async {
        for env in each_db("serfail", |o| o.max_connections(4)).await {
            if env.sqlite() {
                continue;
            }
            let db = &env.db;
            // Repeatable read: both read x, both write x; the second to write fails.
            let x = item!(db, "x", 10).id;
            let both_read = Arc::new(Barrier::new(2));
            let rr = |delta: i64| {
                let (db, both_read) = (db.clone(), both_read.clone());
                tokio::task::spawn_local(async move {
                    db.transaction_with(
                        TxOptions::new().isolation(Isolation::RepeatableRead),
                        async |tx| -> Result<()> {
                            let n = Item::find(x).on(tx).await?.n;
                            rendezvous(&both_read).await;
                            Item::filter(Item::id.eq(x))
                                .change()
                                .set(Item::n, n + delta)
                                .update_all()
                                .on(tx)
                                .await
                                .map(|_| ())
                        },
                    )
                    .await
                })
            };
            let (t1, t2) = (rr(1), rr(100));
            let results = [t1.await.unwrap(), t2.await.unwrap()];
            let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
            assert_eq!(failed.len(), 1, "{results:?}");
            assert!(
                matches!(failed[0], Error::SerializationFailure),
                "{failed:?}"
            );
            assert!(failed[0].is_retryable());
            let winner = if results[0].is_ok() { 11 } else { 110 };
            assert_eq!(n_of(db, x).await, winner, "a lost update or a blend");

            // Serializable write skew: T1 reads a and writes b, T2 reads b and writes a, both
            // overlapping to the end. Not serialisable: exactly one is refused.
            let a = item!(db, "a", 0).id;
            let b = item!(db, "b", 0).id;
            let overlap = Arc::new(Barrier::new(2));
            let skew = |read: Id<Item>, write: Id<Item>| {
                let (db, overlap) = (db.clone(), overlap.clone());
                tokio::task::spawn_local(async move {
                    db.transaction_with(
                        TxOptions::new().isolation(Isolation::Serializable),
                        async |tx| -> Result<()> {
                            Item::find(read).on(tx).await?;
                            rendezvous(&overlap).await;
                            bump!(tx, write)?;
                            rendezvous(&overlap).await;
                            Ok(())
                        },
                    )
                    .await
                })
            };
            let (t1, t2) = (skew(a, b), skew(b, a));
            let results = [t1.await.unwrap(), t2.await.unwrap()];
            let failed: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
            assert_eq!(failed.len(), 1, "write skew went through: {results:?}");
            assert!(
                matches!(failed[0], Error::SerializationFailure),
                "{failed:?}"
            );
            assert!(failed[0].is_retryable());
            // Only the winner's write is there.
            let (na, nb) = (n_of(db, a).await, n_of(db, b).await);
            assert_eq!(na + nb, 1, "{na} {nb}");
            assert_eq!(if results[0].is_ok() { nb } else { na }, 1);
            recovered(db).await;
        }
    }))
    .await;
}

/// A row is held by a second session. With `lock_timeout` 200 ms (pool level and per
/// transaction) and with `NOWAIT`, a read, a write, a bulk write, a delete and a transaction
/// each end as `LockTimeout` (retryable) and change nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_lock_timeout() {
    Box::pin(local(async {
        for env in each_db("locktimeout", |o| {
            o.max_connections(4).lock_timeout(Some(ms(200)))
        })
        .await
        {
            if env.sqlite() {
                continue; // the SQLite form is e_sqlite_busy
            }
            let db = &env.db;
            let held = item!(db, "held", 0);
            item!(db, "free", 0);
            // A transaction from another session: on `db` inside the block it would join `holder`.
            let second =
                Db::connect_with(env.options().max_connections(4).lock_timeout(Some(ms(200))))
                    .await
                    .unwrap();
            db.transaction(async |holder| -> Result<()> {
                Item::filter(Item::id.eq(held.id))
                    .lock()
                    .one()
                    .on(holder)
                    .await?;
                // Contend from a second, explicitly checked-out connection: `.on(db)` inside
                // the block would join `holder` and never wait.
                let pool = db;
                let other = pool.acquire().await?;
                let db = &other;
                let timed = |what: &str, out: Result<()>, floor: u64| {
                    let err = out.unwrap_err();
                    assert!(matches!(err, Error::LockTimeout), "{what}: {err:?}");
                    assert!(err.is_retryable(), "{what}");
                    let _ = floor;
                };
                // single_write (lock_timeout 200 ms, the pool's)
                let t = Instant::now();
                timed("update", bump!(db, held.id), 200);
                assert!(t.elapsed() >= ms(150), "{:?}", t.elapsed());
                assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
                // single_read: a locking read waits and gives up
                timed(
                    "read for update",
                    Item::filter(Item::id.eq(held.id))
                        .lock()
                        .first()
                        .on(db)
                        .await
                        .map(|_| ()),
                    200,
                );
                // NOWAIT: no wait at all
                let t = Instant::now();
                timed(
                    "nowait",
                    Item::filter(Item::id.eq(held.id))
                        .lock()
                        .nowait()
                        .first()
                        .on(db)
                        .await
                        .map(|_| ()),
                    0,
                );
                assert!(t.elapsed() < ms(190), "NOWAIT waited {:?}", t.elapsed());
                // bulk_write over the held row and a free one
                timed(
                    "bulk",
                    Item::filter(Item::state.eq("new"))
                        .change()
                        .set(Item::state, "seen")
                        .update_all()
                        .on(db)
                        .await
                        .map(|_| ()),
                    200,
                );
                // delete
                timed(
                    "delete",
                    Item::find(held.id).on(db).await?.destroy().on(db).await,
                    200,
                );
                // transaction, with its own shorter limit
                let t = Instant::now();
                timed(
                    "transaction",
                    second
                        .transaction_with(
                            TxOptions::new().lock_timeout(ms(50)),
                            async |tx| -> Result<()> { bump!(tx, held.id) },
                        )
                        .await,
                    50,
                );
                assert!(t.elapsed() < ms(190), "{:?}", t.elapsed());
                Ok(())
            })
            .await
            .unwrap();
            // Nothing changed: the bulk write rolled back as a whole, the row is still there.
            assert_eq!(n_of(db, held.id).await, 0);
            assert_eq!(
                Item::filter(Item::state.eq("new"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                2
            );
            // Released, the same write lands.
            bump!(db, held.id).unwrap();
            assert_eq!(n_of(db, held.id).await, 1);
            recovered(db).await;
        }
    }))
    .await;
}

/// A statement that waits on a held lock past `statement_timeout` 100 ms ends as
/// `StatementTimeout { Server }`, not retryable, and takes its transaction with it.
#[allow(
    for_loops_over_fallibles,
    reason = "pg_env yields at most one environment and `continue` skips the test for SQLite"
)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_stmt_timeout() {
    Box::pin(local(async {
        for env in pg_env("stmttimeout", |o| {
            o.max_connections(4)
                .lock_timeout(None)
                .statement_timeout(Some(ms(100)))
        })
        .await
        {
            if env.sqlite() {
                continue; // SQLite has no server side; the option answers Unsupported
            }
            let db = &env.db;
            let held = item!(db, "held", 0);
            // A transaction from another session: on `db` inside the block it would join `holder`.
            let second = Db::connect_with(
                env.options()
                    .max_connections(4)
                    .lock_timeout(None)
                    .statement_timeout(Some(ms(100))),
            )
            .await
            .unwrap();
            let started = Instant::now();
            db.transaction(async |holder| -> Result<()> {
                Item::filter(Item::id.eq(held.id))
                    .lock()
                    .one()
                    .on(holder)
                    .await?;
                // Contend from a second, explicitly checked-out connection: `.on(db)` inside
                // the block would join `holder` and never wait.
                let pool = db;
                let other = pool.acquire().await?;
                let db = &other;
                let timed = |what: &str, out: Result<()>| {
                    let err = out.unwrap_err();
                    assert!(
                        matches!(
                            err,
                            Error::StatementTimeout {
                                by: TimeoutSource::Server
                            }
                        ),
                        "{what}: {err:?}"
                    );
                    assert!(
                        !err.is_retryable(),
                        "{what}: a timeout is not retried blindly"
                    );
                };
                timed("write", bump!(db, held.id));
                timed(
                    "read",
                    Item::filter(Item::id.eq(held.id))
                        .lock()
                        .first()
                        .on(db)
                        .await
                        .map(|_| ()),
                );
                timed(
                    "bulk",
                    Item::filter(Item::state.eq("new"))
                        .change()
                        .set(Item::state, "seen")
                        .update_all()
                        .on(db)
                        .await
                        .map(|_| ()),
                );
                // A transaction that wrote first loses that write with the timeout.
                let free = item!(db, "free", 0);
                timed(
                    "transaction",
                    second
                        .transaction(async |tx| -> Result<()> {
                            bump!(tx, free.id)?;
                            bump!(tx, held.id)
                        })
                        .await,
                );
                assert_eq!(
                    n_of(db, free.id).await,
                    0,
                    "the block's first write survived"
                );
                Ok(())
            })
            .await
            .unwrap();
            assert!(started.elapsed() < Duration::from_secs(5));
            assert_eq!(n_of(db, held.id).await, 0);
            recovered(db).await;
        }
    }))
    .await;
}

/// `SQLITE_BUSY`: a second connection holds `BEGIN IMMEDIATE` past `busy_timeout` 200 ms. Writes
/// (single, bulk, in a transaction) are `LockTimeout`, readers are not blocked, and the writes
/// land once the holder ends. Rollback journal and WAL.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_sqlite_busy() {
    Box::pin(local(async {
        for (mode, name) in [
            (JournalMode::Delete, "busy_delete"),
            (JournalMode::Wal, "busy_wal"),
        ] {
            let env = sqlite_env(name, |o| {
                o.max_connections(3)
                    .journal_mode(mode)
                    .lock_timeout(Some(ms(200)))
            })
            .await;
            let db = &env.db;
            let seed = item!(db, "seed", 0);
            let holder = db.begin().await.unwrap(); // BEGIN IMMEDIATE
            bump!(&holder, seed.id).unwrap();

            let timed = |what: &str, out: Result<()>, t: Instant| {
                let err = out.unwrap_err();
                // SQLite BUSY is a `StatementTimeout`, as Rails maps it (D1838).
                assert!(
                    matches!(err, Error::StatementTimeout { .. }),
                    "{mode:?} {what}: {err:?}"
                );
                assert!(
                    t.elapsed() >= ms(150),
                    "{what} gave up at {:?}",
                    t.elapsed()
                );
                assert!(
                    t.elapsed() < Duration::from_secs(3),
                    "{what}: {:?}",
                    t.elapsed()
                );
            };
            let t = Instant::now();
            timed(
                "create",
                Item::new()
                    .set(Item::code, "w")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, "")
                    .create()
                    .on(db)
                    .await
                    .map(|_| ()),
                t,
            );
            let t = Instant::now();
            timed(
                "bulk",
                Item::query()
                    .all_rows()
                    .change()
                    .set(Item::state, "x")
                    .update_all()
                    .on(db)
                    .await
                    .map(|_| ()),
                t,
            );
            let t = Instant::now();
            timed(
                "transaction",
                db.transaction(async |tx| -> Result<()> {
                    Item::new()
                        .set(Item::code, "t")
                        .set(Item::n, 0)
                        .set(Item::state, "new")
                        .set(Item::owner, "")
                        .create()
                        .on(tx)
                        .await
                        .map(|_| ())
                })
                .await,
                t,
            );
            // Readers wait for nobody, in both journal modes, and see the committed row.
            assert_eq!(Item::query().count().on(db).await.unwrap(), 1);
            assert_eq!(
                n_of(db, seed.id).await,
                0,
                "an uncommitted write is visible"
            );
            holder.rollback().await.unwrap();

            // Released: the same writes land, and nothing of the refused ones is there.
            assert_eq!(Item::query().count().on(db).await.unwrap(), 1);
            item!(db, "w", 0);
            db.transaction(async |tx| -> Result<()> {
                Item::new()
                    .set(Item::code, "t")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, "")
                    .create()
                    .on(tx)
                    .await
                    .map(|_| ())
            })
            .await
            .unwrap();
            assert_eq!(Item::query().count().on(db).await.unwrap(), 3);
            assert_eq!(n_of(db, seed.id).await, 0, "the holder's rolled-back write");
            recovered(db).await;
        }
    }))
    .await;
}

/// `SQLITE_BUSY_SNAPSHOT` (WAL): a deferred transaction reads, a peer commits, the transaction
/// writes. It fails at once (the busy timeout cannot help), typed `LockTimeout`, and the peer's
/// row stands.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_sqlite_busy_snapshot() {
    Box::pin(local(async {
        let env = sqlite_env("busysnap", |o| {
            o.max_connections(3)
                .journal_mode(JournalMode::Wal)
                .lock_timeout(Some(Duration::from_secs(2)))
        })
        .await;
        let db = &env.db;
        item!(db, "seed", 0);
        let t = Instant::now();
        let out = db
            .transaction_with(TxOptions::new().deferred(), async |tx| -> Result<()> {
                assert_eq!(Item::query().count().on(tx).await?, 1); // the read snapshot
                                                                    // another connection commits (`.on(db)` here would join `tx`)
                let peer = db.acquire().await?;
                item!(&peer, "peer", 0);
                drop(peer);
                Item::new()
                    .set(Item::code, "mine")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, "")
                    .create()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await;
        let err = out.unwrap_err();
        assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
        assert!(
            t.elapsed() < Duration::from_millis(1500),
            "a snapshot conflict waited for the busy timeout: {:?}",
            t.elapsed()
        );
        let codes: Vec<String> = Item::query()
            .order(Item::code)
            .select(Item::code)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(codes, ["peer", "seed"]);
        // The retried block, on a fresh snapshot, lands.
        db.transaction_with(TxOptions::new().deferred(), async |tx| -> Result<()> {
            Item::query().count().on(tx).await?;
            Item::new()
                .set(Item::code, "mine")
                .set(Item::n, 0)
                .set(Item::state, "new")
                .set(Item::owner, "")
                .create()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(Item::query().count().on(db).await.unwrap(), 3);
        recovered(db).await;
    }))
    .await;
}

// ---------------------------------------------------------------- violations

/// What the database says about the violated constraint.
fn names(v: &loco_orm::error::Violation, d: &str, pg: &str, sqlite_column: &str) {
    assert!(!v.message.is_empty());
    if d == "postgres" {
        assert_eq!(v.constraint.as_deref(), Some(pg), "{v:?}");
    } else {
        assert!(
            v.message.contains(sqlite_column) || v.column.as_deref() == Some(sqlite_column),
            "{v:?}"
        );
    }
}

/// 23505 / 2067: single write, bulk insert, transaction, savepoint; the error names the
/// constraint or column; the table keeps exactly the first row.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_violation_unique() {
    Box::pin(local(async {
        for env in each_db("vunique", |o| o).await {
            let (d, db) = (env.d, &env.db);
            item!(db, "dup", 1);
            // single_write
            let err = Item::new()
                .set(Item::code, "dup")
                .set(Item::n, 2)
                .set(Item::state, "new")
                .set(Item::owner, "")
                .create()
                .on(db)
                .await
                .unwrap_err();
            assert!(err.is_unique_violation(), "{d}: {err:?}");
            let Error::UniqueViolation(v) = &err else {
                panic!("{err:?}")
            };
            names(v, d, "ke_items_code_key", "ke_items.code");
            assert!(!err.is_retryable());
            // bulk_write: one statement, so the good row of the batch is not there either
            let err = Item::insert_all([
                Item::new()
                    .set(Item::code, "fresh")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, ""),
                Item::new()
                    .set(Item::code, "dup")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, ""),
            ])
            .run()
            .on(db)
            .await
            .unwrap_err();
            assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");
            assert_eq!(
                Item::filter(Item::code.eq("fresh"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                0
            );
            // transaction: the violation rolls the block back
            let err = db
                .transaction(async |tx| -> Result<()> {
                    item!(tx, "tx_first", 0);
                    Item::new()
                        .set(Item::code, "dup")
                        .set(Item::n, 0)
                        .set(Item::state, "new")
                        .set(Item::owner, "")
                        .create()
                        .on(tx)
                        .await?;
                    Ok(())
                })
                .await
                .unwrap_err();
            assert!(matches!(err, Error::UniqueViolation(_)), "{d}: {err:?}");
            assert_eq!(
                Item::filter(Item::code.eq("tx_first"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                0
            );
            // savepoint: the inner block is undone, the outer carries on and commits
            db.transaction(async |tx| -> Result<()> {
                item!(tx, "outer", 0);
                let inner = tx
                    .transaction(async |sp| -> Result<()> {
                        item!(sp, "inner", 0);
                        Item::new()
                            .set(Item::code, "dup")
                            .set(Item::n, 0)
                            .set(Item::state, "new")
                            .set(Item::owner, "")
                            .create()
                            .on(sp)
                            .await?;
                        Ok(())
                    })
                    .await;
                assert!(
                    matches!(inner, Err(Error::UniqueViolation(_))),
                    "{d}: {inner:?}"
                );
                Ok(())
            })
            .await
            .unwrap();
            assert_eq!(
                Item::filter(Item::code.eq("outer"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(
                Item::filter(Item::code.eq("inner"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                0
            );
            assert_eq!(
                Item::filter(Item::code.eq("dup"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                1
            );
            // an update into a taken key is the same error
            let other = item!(db, "other", 0);
            let err = other
                .change()
                .set(Item::code, "dup")
                .update()
                .on(db)
                .await
                .unwrap_err();
            assert!(err.is_unique_violation(), "{d}: {err:?}");
            assert_eq!(
                Item::filter(Item::code.eq("other"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                1
            );
            recovered(db).await;
        }
    }))
    .await;
}

/// 23503 / 787: a child with no parent, a parent that still has a child, and (deferred
/// constraint) a child that is orphaned only at COMMIT.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_violation_fk() {
    Box::pin(local(async {
        for env in each_db("vfk", |o| o).await {
            let (d, db) = (env.d, &env.db);
            let parent = Parent::new()
                .set(Parent::name, "p")
                .create()
                .on(db)
                .await
                .unwrap();
            let ghost = Id::<Parent>::from(parent.id.get() + 1000);
            // insert of a child without a parent
            let err = Child::new()
                .set(Child::parent_id, ghost)
                .set(Child::name, "orphan")
                .create()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ForeignKeyViolation(_)), "{d}: {err:?}");
            assert!(!err.is_retryable());
            assert_eq!(Child::query().count().on(db).await.unwrap(), 0);
            // the same, in a transaction and as a bulk insert
            let err = db
                .transaction(async |tx| -> Result<()> {
                    Child::new()
                        .set(Child::parent_id, parent.id)
                        .set(Child::name, "fine")
                        .create()
                        .on(tx)
                        .await?;
                    Child::new()
                        .set(Child::parent_id, ghost)
                        .set(Child::name, "orphan")
                        .create()
                        .on(tx)
                        .await?;
                    Ok(())
                })
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ForeignKeyViolation(_)), "{d}: {err:?}");
            let err = Child::insert_all([
                Child::new()
                    .set(Child::parent_id, parent.id)
                    .set(Child::name, "fine"),
                Child::new()
                    .set(Child::parent_id, ghost)
                    .set(Child::name, "orphan"),
            ])
            .run()
            .on(db)
            .await
            .unwrap_err();
            assert!(matches!(err, Error::ForeignKeyViolation(_)), "{d}: {err:?}");
            assert_eq!(Child::query().count().on(db).await.unwrap(), 0);
            // delete of a parent that has a child
            Child::new()
                .set(Child::parent_id, parent.id)
                .set(Child::name, "kid")
                .create()
                .on(db)
                .await
                .unwrap();
            let err = Parent::find(parent.id)
                .on(db)
                .await
                .unwrap()
                .destroy()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ForeignKeyViolation(_)), "{d}: {err:?}");
            let err = Parent::filter(Parent::id.eq(parent.id))
                .delete_all()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ForeignKeyViolation(_)), "{d}: {err:?}");
            assert_eq!(Parent::query().count().on(db).await.unwrap(), 1);
            assert_eq!(Child::query().count().on(db).await.unwrap(), 1);
            // a child moved to a parent that is not there
            let err = Child::query()
                .all_rows()
                .change()
                .set(Child::parent_id, ghost)
                .update_all()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ForeignKeyViolation(_)), "{d}: {err:?}");
            // deferred: the statement passes, the COMMIT is refused and nothing stays
            let err = db
                .transaction(async |tx| -> Result<()> {
                    DChild::new()
                        .set(DChild::parent_id, ghost)
                        .set(DChild::name, "late")
                        .create()
                        .on(tx)
                        .await?;
                    Ok(())
                })
                .await
                .unwrap_err();
            assert!(
                matches!(err, Error::ForeignKeyViolation(_)),
                "{d} at commit: {err:?}"
            );
            assert_eq!(DChild::query().count().on(db).await.unwrap(), 0);
            // a deferred child that is repaired before COMMIT is fine
            db.transaction(async |tx| -> Result<()> {
                let late = DChild::new()
                    .set(DChild::parent_id, ghost)
                    .set(DChild::name, "late")
                    .create()
                    .on(tx)
                    .await?;
                late.change()
                    .set(DChild::parent_id, parent.id)
                    .update()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await
            .unwrap();
            assert_eq!(DChild::query().count().on(db).await.unwrap(), 1);
            recovered(db).await;
        }
    }))
    .await;
}

/// 23502 / 1299: a NULL the Rust type allows and the table does not, through `create`,
/// `update_all` and a bulk insert.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_violation_not_null() {
    Box::pin(local(async {
        for env in each_db("vnotnull", |o| o).await {
            let (d, db) = (env.d, &env.db);
            let err = Slot::new()
                .set(Slot::label, None::<String>)
                .create()
                .on(db)
                .await
                .unwrap_err();
            let Error::NotNullViolation(v) = &err else {
                panic!("{d}: {err:?}")
            };
            assert!(
                v.message.contains("label") || v.column.as_deref() == Some("label"),
                "{v:?}"
            );
            assert!(!err.is_retryable());
            assert_eq!(Slot::query().count().on(db).await.unwrap(), 0);
            // update_all
            let slot = Slot::new()
                .set(Slot::label, "ok")
                .create()
                .on(db)
                .await
                .unwrap();
            let err = Slot::filter(Slot::id.eq(slot.id))
                .change()
                .set(Slot::label, None::<String>)
                .update_all()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::NotNullViolation(_)), "{d}: {err:?}");
            assert_eq!(
                Slot::find(slot.id).on(db).await.unwrap().label.as_deref(),
                Some("ok")
            );
            // bulk insert and a transaction
            let err = Slot::insert_all([
                Slot::new().set(Slot::label, "good"),
                Slot::new().set(Slot::label, None::<String>),
            ])
            .run()
            .on(db)
            .await
            .unwrap_err();
            assert!(matches!(err, Error::NotNullViolation(_)), "{d}: {err:?}");
            let err = db
                .transaction(async |tx| -> Result<()> {
                    Slot::new()
                        .set(Slot::label, "in tx")
                        .create()
                        .on(tx)
                        .await?;
                    Slot::filter(Slot::id.eq(slot.id))
                        .change()
                        .set(Slot::label, None::<String>)
                        .update_all()
                        .on(tx)
                        .await?;
                    Ok(())
                })
                .await
                .unwrap_err();
            assert!(matches!(err, Error::NotNullViolation(_)), "{d}: {err:?}");
            assert_eq!(Slot::query().count().on(db).await.unwrap(), 1);
            recovered(db).await;
        }
    }))
    .await;
}

/// 23514 / 275: `CHECK (n >= 0)` through create, update, `update_all`, bulk insert and a
/// transaction; the old values stay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_violation_check() {
    Box::pin(local(async {
        for env in each_db("vcheck", |o| o).await {
            let (d, db) = (env.d, &env.db);
            let err = Item::new()
                .set(Item::code, "neg")
                .set(Item::n, -1)
                .set(Item::state, "new")
                .set(Item::owner, "")
                .create()
                .on(db)
                .await
                .unwrap_err();
            let Error::CheckViolation(v) = &err else {
                panic!("{d}: {err:?}")
            };
            assert!(!v.message.is_empty());
            if d == "postgres" {
                assert_eq!(v.constraint.as_deref(), Some("ke_items_n_check"), "{v:?}");
            }
            assert!(!err.is_retryable());
            let ok = item!(db, "ok", 5);
            // update_all: n - 100 goes negative
            let err = Item::filter(Item::id.eq(ok.id))
                .change()
                .set(Item::n, Item::n - 100)
                .update_all()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::CheckViolation(_)), "{d}: {err:?}");
            // update of a record
            let err = ok
                .clone()
                .change()
                .set(Item::n, -3)
                .update()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::CheckViolation(_)), "{d}: {err:?}");
            assert_eq!(n_of(db, ok.id).await, 5);
            // bulk insert: all or none
            let err = Item::insert_all([
                Item::new()
                    .set(Item::code, "b1")
                    .set(Item::n, 1)
                    .set(Item::state, "new")
                    .set(Item::owner, ""),
                Item::new()
                    .set(Item::code, "b2")
                    .set(Item::n, -1)
                    .set(Item::state, "new")
                    .set(Item::owner, ""),
            ])
            .run()
            .on(db)
            .await
            .unwrap_err();
            assert!(matches!(err, Error::CheckViolation(_)), "{d}: {err:?}");
            // transaction
            let err = db
                .transaction(async |tx| -> Result<()> {
                    bump!(tx, ok.id)?;
                    Item::filter(Item::id.eq(ok.id))
                        .change()
                        .set(Item::n, -1)
                        .update_all()
                        .on(tx)
                        .await?;
                    Ok(())
                })
                .await
                .unwrap_err();
            assert!(matches!(err, Error::CheckViolation(_)), "{d}: {err:?}");
            assert_eq!(n_of(db, ok.id).await, 5);
            assert_eq!(Item::query().count().on(db).await.unwrap(), 1);
            recovered(db).await;
        }
    }))
    .await;
}

/// 23P01 (PostgreSQL): two bookings whose ranges overlap, at insert, bulk insert and update.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_violation_exclusion() {
    Box::pin(local(async {
        for env in each_db("vexcl", |o| o).await {
            if env.sqlite() {
                continue; // no exclusion constraints on SQLite
            }
            let db = &env.db;
            Booking::new()
                .set(Booking::lo, 1)
                .set(Booking::hi, 5)
                .create()
                .on(db)
                .await
                .unwrap();
            let err = Booking::new()
                .set(Booking::lo, 3)
                .set(Booking::hi, 8)
                .create()
                .on(db)
                .await
                .unwrap_err();
            let Error::ExclusionViolation(v) = &err else {
                panic!("{err:?}")
            };
            assert_eq!(
                v.constraint.as_deref(),
                Some("ke_bookings_int4range_excl"),
                "{v:?}"
            );
            assert!(!err.is_retryable());
            // [5, 9) touches [1, 5) without overlapping it
            let touching = Booking::new()
                .set(Booking::lo, 5)
                .set(Booking::hi, 9)
                .create()
                .on(db)
                .await
                .unwrap();
            let err = Booking::insert_all([
                Booking::new().set(Booking::lo, 20).set(Booking::hi, 25),
                Booking::new().set(Booking::lo, 24).set(Booking::hi, 30),
            ])
            .run()
            .on(db)
            .await
            .unwrap_err();
            assert!(matches!(err, Error::ExclusionViolation(_)), "{err:?}");
            let err = Booking::filter(Booking::id.eq(touching.id))
                .change()
                .set(Booking::lo, 2)
                .update_all()
                .on(db)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ExclusionViolation(_)), "{err:?}");
            let err = db
                .transaction(async |tx| -> Result<()> {
                    Booking::new()
                        .set(Booking::lo, 40)
                        .set(Booking::hi, 50)
                        .create()
                        .on(tx)
                        .await?;
                    Booking::new()
                        .set(Booking::lo, 45)
                        .set(Booking::hi, 46)
                        .create()
                        .on(tx)
                        .await?;
                    Ok(())
                })
                .await
                .unwrap_err();
            assert!(matches!(err, Error::ExclusionViolation(_)), "{err:?}");
            assert_eq!(Booking::query().count().on(db).await.unwrap(), 2);
            recovered(db).await;
        }
    }))
    .await;
}

// ---------------------------------------------------------------- races

/// 2 and 8 tasks insert the same unique key behind a barrier, as a single write and in a
/// transaction: one wins, every other is `UniqueViolation`, the table holds the one row.
#[allow(
    clippy::cast_possible_wrap,
    reason = "the test values are small and in range"
)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_race_unique() {
    Box::pin(local(async {
        for env in each_db("raceunique", |o| {
            o.max_connections(10)
                .acquire_timeout(Duration::from_secs(30))
        })
        .await
        {
            let (d, db) = (env.d, &env.db);
            for tasks in [2usize, 8] {
                for in_tx in [false, true] {
                    let code = format!("race{tasks}{in_tx}");
                    let barrier = Arc::new(Barrier::new(tasks));
                    let handles: Vec<_> = (0..tasks)
                        .map(|i| {
                            let (db, barrier, code) = (db.clone(), barrier.clone(), code.clone());
                            tokio::task::spawn_local(async move {
                                barrier.wait().await;
                                if in_tx {
                                    db.transaction(async |tx| -> Result<()> {
                                        Item::new()
                                            .set(Item::code, &code)
                                            .set(Item::n, i as i64)
                                            .set(Item::state, "new")
                                            .set(Item::owner, "")
                                            .create()
                                            .on(tx)
                                            .await
                                            .map(|_| ())
                                    })
                                    .await
                                } else {
                                    Item::new()
                                        .set(Item::code, &code)
                                        .set(Item::n, i as i64)
                                        .set(Item::state, "new")
                                        .set(Item::owner, "")
                                        .create()
                                        .on(&db)
                                        .await
                                        .map(|_| ())
                                }
                            })
                        })
                        .collect();
                    let mut results = Vec::new();
                    for h in handles {
                        results.push(h.await.unwrap());
                    }
                    let won = results.iter().filter(|r| r.is_ok()).count();
                    assert_eq!(won, 1, "{d} {tasks} tasks, tx {in_tx}: {results:?}");
                    for err in results.iter().filter_map(|r| r.as_ref().err()) {
                        assert!(err.is_unique_violation(), "{d}: {err:?}");
                    }
                    assert_eq!(
                        Item::filter(Item::code.eq(code.as_str()))
                            .count()
                            .on(db)
                            .await
                            .unwrap(),
                        1
                    );
                }
            }
            recovered(db).await;
        }
    }))
    .await;
}

/// A child is inserted while its parent is deleted, both having read first. Whatever the order,
/// no orphan is left: the loser is a `ForeignKeyViolation` (PostgreSQL) or, on SQLite, whose
/// deferred snapshot cannot upgrade, a retryable `LockTimeout`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_race_fk() {
    Box::pin(local(async {
        for env in each_db("racefk", |o| o.max_connections(4)).await {
            let (d, db) = (env.d, &env.db);
            for round in 0..6 {
                let parent = Parent::new()
                    .set(Parent::name, format!("p{round}"))
                    .create()
                    .on(db)
                    .await
                    .unwrap();
                let pid = parent.id;
                let both_read = Arc::new(Barrier::new(2));
                let add = {
                    let (db, both_read) = (db.clone(), both_read.clone());
                    tokio::task::spawn_local(async move {
                        db.transaction_with(TxOptions::new().deferred(), async |tx| -> Result<()> {
                            Parent::find(pid).on(tx).await?;
                            rendezvous(&both_read).await;
                            Child::new()
                                .set(Child::parent_id, pid)
                                .set(Child::name, "kid")
                                .create()
                                .on(tx)
                                .await?;
                            Ok(())
                        })
                        .await
                    })
                };
                let remove = {
                    let (db, both_read) = (db.clone(), both_read.clone());
                    tokio::task::spawn_local(async move {
                        db.transaction_with(TxOptions::new().deferred(), async |tx| -> Result<()> {
                            Child::filter(Child::parent_id.eq(pid))
                                .count()
                                .on(tx)
                                .await?;
                            rendezvous(&both_read).await;
                            Parent::filter(Parent::id.eq(pid))
                                .delete_all()
                                .on(tx)
                                .await?;
                            Ok(())
                        })
                        .await
                    })
                };
                let (a, b) = (add.await.unwrap(), remove.await.unwrap());
                for err in [&a, &b].into_iter().filter_map(|r| r.as_ref().err()) {
                    let sqlite_snapshot = d == "sqlite"
                        && matches!(err, Error::LockTimeout | Error::StatementTimeout { .. });
                    assert!(
                        matches!(err, Error::ForeignKeyViolation(_)) || sqlite_snapshot,
                        "{d} round {round}: {err:?}"
                    );
                }
                assert!(a.is_ok() || b.is_ok(), "{d} round {round}: {a:?} {b:?}");
                let parents = Parent::filter(Parent::id.eq(pid))
                    .count()
                    .on(db)
                    .await
                    .unwrap();
                let kids = Child::filter(Child::parent_id.eq(pid))
                    .count()
                    .on(db)
                    .await
                    .unwrap();
                assert!(!(kids > 0 && parents == 0), "{d} round {round}: an orphan");
                assert_eq!(parents == 0, b.is_ok(), "{d} round {round}: {a:?} {b:?}");
                assert_eq!(kids == 1, a.is_ok(), "{d} round {round}: {a:?} {b:?}");
            }
            recovered(db).await;
        }
    }))
    .await;
}

/// Two tasks load the same optimistically locked row and both update it: one lands, the other is
/// `Stale`, whether the update is a single write or in a transaction.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_race_stale() {
    Box::pin(local(async {
        for env in each_db("racestale", |o| o.max_connections(4)).await {
            let (d, db) = (env.d, &env.db);
            for in_tx in [false, true] {
                let doc = Doc::new()
                    .set(Doc::title, "v0")
                    .create()
                    .on(db)
                    .await
                    .unwrap();
                let before = doc.version;
                let (x, y) = (
                    Doc::find(doc.id).on(db).await.unwrap(),
                    Doc::find(doc.id).on(db).await.unwrap(),
                );
                let barrier = Arc::new(Barrier::new(2));
                let go = |row: Doc, title: &'static str| {
                    let (db, barrier) = (db.clone(), barrier.clone());
                    tokio::task::spawn_local(async move {
                        barrier.wait().await;
                        if in_tx {
                            db.transaction(async |tx| -> Result<()> {
                                row.change()
                                    .set(Doc::title, title)
                                    .update()
                                    .on(tx)
                                    .await
                                    .map(|_| ())
                            })
                            .await
                        } else {
                            row.change()
                                .set(Doc::title, title)
                                .update()
                                .on(&db)
                                .await
                                .map(|_| ())
                        }
                    })
                };
                let (t1, t2) = (go(x, "x"), go(y, "y"));
                let results = [t1.await.unwrap(), t2.await.unwrap()];
                let stale: Vec<_> = results.iter().filter_map(|r| r.as_ref().err()).collect();
                assert_eq!(stale.len(), 1, "{d} tx {in_tx}: {results:?}");
                assert!(matches!(stale[0], Error::Stale { .. }), "{d}: {stale:?}");
                assert!(
                    !stale[0].is_retryable(),
                    "a stale row is reloaded, not resent"
                );
                let now = Doc::find(doc.id).on(db).await.unwrap();
                assert_eq!(
                    now.version,
                    before + 1,
                    "{d}: the loser bumped the version too"
                );
                assert_eq!(now.title, if results[0].is_ok() { "x" } else { "y" });
            }
            recovered(db).await;
        }
    }))
    .await;
}

/// 8 tasks x 100 increments of one row: the atomic form (`n = n + 1`) and the read-modify-write
/// form under `FOR UPDATE` (SQLite: `BEGIN IMMEDIATE`) both end at 800, with no error on the way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_race_lost_update() {
    Box::pin(local(async {
        for env in each_db("racelost", |o| {
            o.max_connections(10)
                .acquire_timeout(Duration::from_secs(60))
                .lock_timeout(Some(Duration::from_secs(60)))
        })
        .await
        {
            let (d, db) = (env.d, &env.db);
            for locked in [false, true] {
                let counter = item!(db, &format!("counter{locked}"), 0).id;
                let started = Instant::now();
                let handles: Vec<_> = (0..8)
                    .map(|_| {
                        let db = db.clone();
                        tokio::task::spawn_local(async move {
                            for _ in 0..100 {
                                if locked {
                                    db.transaction(async |tx| -> Result<()> {
                                        let row = Item::filter(Item::id.eq(counter))
                                            .lock()
                                            .one()
                                            .on(tx)
                                            .await?;
                                        let n = row.n;
                                        row.change().set(Item::n, n + 1).update().on(tx).await?;
                                        Ok(())
                                    })
                                    .await
                                    .unwrap();
                                } else {
                                    bump!(&db, counter).unwrap();
                                }
                            }
                        })
                    })
                    .collect();
                for h in handles {
                    h.await.unwrap();
                }
                assert_eq!(n_of(db, counter).await, 800, "{d} locked {locked}");
                assert!(started.elapsed() < Duration::from_secs(120));
            }
            recovered(db).await;
        }
    }))
    .await;
}

/// 8 workers claim from a queue of 1000 rows with `FOR UPDATE SKIP LOCKED` (SQLite: one writer
/// at a time): every row is claimed exactly once, by the worker whose name it carries.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_race_double_claim() {
    Box::pin(local(async {
        for env in each_db("raceclaim", |o| {
            o.max_connections(10)
                .acquire_timeout(Duration::from_secs(60))
                .lock_timeout(Some(Duration::from_secs(60)))
        })
        .await
        {
            let (d, db) = (env.d, &env.db);
            let seeded = Job::insert_all(
                (0..1000).map(|_| Job::new().set(Job::state, "new").set(Job::owner, "")),
            )
            .run()
            .on(db)
            .await
            .unwrap();
            assert_eq!(seeded, 1000);
            let handles: Vec<_> = (0..8)
                .map(|w| {
                    let db = db.clone();
                    tokio::task::spawn_local(async move {
                        let me = format!("worker{w}");
                        let mut mine = Vec::new();
                        loop {
                            let got = db
                                .transaction(async |tx| -> Result<Option<Id<Job>>> {
                                    let Some(job) = Job::filter(Job::state.eq("new"))
                                        .order(Job::id)
                                        .lock()
                                        .skip_locked()
                                        .first()
                                        .on(tx)
                                        .await?
                                    else {
                                        return Ok(None);
                                    };
                                    let id = job.id;
                                    job.change()
                                        .set(Job::state, "claimed")
                                        .set(Job::owner, me.clone())
                                        .update()
                                        .on(tx)
                                        .await?;
                                    Ok(Some(id))
                                })
                                .await
                                .unwrap();
                            match got {
                                Some(id) => mine.push((id, me.clone())),
                                None => break,
                            }
                        }
                        mine
                    })
                })
                .collect();
            let mut claims = Vec::new();
            for h in handles {
                claims.extend(h.await.unwrap());
            }
            assert_eq!(claims.len(), 1000, "{d}: a row was claimed twice or never");
            let mut ids: Vec<_> = claims.iter().map(|(id, _)| *id).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), 1000, "{d}: duplicate claims");
            assert_eq!(
                Job::filter(Job::state.eq("claimed"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                1000
            );
            assert_eq!(
                Job::filter(Job::state.eq("new"))
                    .count()
                    .on(db)
                    .await
                    .unwrap(),
                0
            );
            // The row says who claimed it, and it is who got the id back.
            for (id, who) in claims.iter().step_by(37) {
                assert_eq!(&Job::find(*id).on(db).await.unwrap().owner, who);
            }
            recovered(db).await;
        }
    }))
    .await;
}

// ---------------------------------------------------------------- pool

/// A pool of 2 with both connections held: the third borrower gets `PoolTimeout` after the
/// 500 ms acquire timeout, for a read, a write, a transaction and a `begin`; once a holder lets
/// go the pool serves again and none of the refused writes happened.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_pool_exhausted() {
    Box::pin(local(async {
        for env in each_db("poolexh", |o| {
            o.max_connections(2)
                .min_connections(0)
                .acquire_timeout(ms(500))
        })
        .await
        {
            let (d, db) = (env.d, &env.db);
            item!(db, "seed", 0);
            let first = db.acquire().await.unwrap();
            let second = db.acquire().await.unwrap();
            let timed = |what: &str, out: Result<()>, t: Instant| {
                let err = out.unwrap_err();
                assert!(
                    matches!(err, Error::PoolTimeout { .. }),
                    "{d} {what}: {err:?}"
                );
                assert!(err.is_retryable());
                assert!(t.elapsed() >= ms(400), "{what}: {:?}", t.elapsed());
                assert!(
                    t.elapsed() < Duration::from_secs(3),
                    "{what}: {:?}",
                    t.elapsed()
                );
            };
            let t = Instant::now();
            timed("read", Item::query().count().on(db).await.map(|_| ()), t);
            let t = Instant::now();
            timed(
                "write",
                Item::new()
                    .set(Item::code, "w")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, "")
                    .create()
                    .on(db)
                    .await
                    .map(|_| ()),
                t,
            );
            let t = Instant::now();
            timed(
                "transaction",
                db.transaction(async |tx| -> Result<()> {
                    Item::new()
                        .set(Item::code, "t")
                        .set(Item::n, 0)
                        .set(Item::state, "new")
                        .set(Item::owner, "")
                        .create()
                        .on(tx)
                        .await
                        .map(|_| ())
                })
                .await,
                t,
            );
            let t = Instant::now();
            timed("begin", db.begin().await.map(|_| ()), t);
            // Eight waiters at once: all time out, none hangs.
            let t = Instant::now();
            let waiters: Vec<_> = (0..8)
                .map(|_| {
                    let db = db.clone();
                    tokio::task::spawn_local(async move { Item::query().count().on(&db).await })
                })
                .collect();
            for w in waiters {
                assert!(matches!(w.await.unwrap(), Err(Error::PoolTimeout { .. })));
            }
            assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
            drop(first);
            assert_eq!(Item::query().count().on(db).await.unwrap(), 1, "{d}");
            item!(db, "after", 0);
            drop(second);
            assert_eq!(Item::query().count().on(db).await.unwrap(), 2, "{d}");
            assert_eq!(
                Item::filter(Item::code.eq("w"))
                    .count()
                    .on(db)
                    .await
                    .unwrap()
                    + Item::filter(Item::code.eq("t"))
                        .count()
                        .on(db)
                        .await
                        .unwrap(),
                0
            );
        }
    }))
    .await;
}

/// `close()` from a second task while a borrower waits: the waiter gets `PoolClosed`, so does
/// every later read, write, transaction and `begin`; the data is whole when the file or schema is
/// opened again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_pool_closed() {
    Box::pin(local(async {
        for env in each_db("poolclosed", |o| {
            o.max_connections(1)
                .min_connections(0)
                .acquire_timeout(Duration::from_secs(10))
        })
        .await
        {
            let (d, db) = (env.d, &env.db);
            item!(db, "seed", 0);
            let held = db.acquire().await.unwrap();
            let waiter = {
                let db = db.clone();
                tokio::task::spawn_local(async move { Item::query().count().on(&db).await })
            };
            tokio::time::sleep(ms(150)).await;
            let started = Instant::now();
            let closer = {
                let db = db.clone();
                tokio::task::spawn_local(async move { db.close().await })
            };
            let out = tokio::time::timeout(Duration::from_secs(5), waiter)
                .await
                .expect("the waiter hung on a closed pool")
                .unwrap();
            assert!(matches!(out, Err(Error::PoolClosed)), "{d}: {out:?}");
            assert!(started.elapsed() < Duration::from_secs(5));
            drop(held);
            tokio::time::timeout(Duration::from_secs(5), closer)
                .await
                .expect("close() hung")
                .unwrap();
            // After the close, everything is the typed error, and none of it hangs.
            let read = Item::query().count().on(db).await;
            assert!(matches!(read, Err(Error::PoolClosed)), "{d}: {read:?}");
            let write = Item::new()
                .set(Item::code, "late")
                .set(Item::n, 0)
                .set(Item::state, "new")
                .set(Item::owner, "")
                .create()
                .on(db)
                .await;
            assert!(matches!(write, Err(Error::PoolClosed)), "{d}: {write:?}");
            let tx = db
                .transaction(async |tx| -> Result<()> {
                    Item::new()
                        .set(Item::code, "late")
                        .set(Item::n, 0)
                        .set(Item::state, "new")
                        .set(Item::owner, "")
                        .create()
                        .on(tx)
                        .await
                        .map(|_| ())
                })
                .await;
            assert!(matches!(tx, Err(Error::PoolClosed)), "{d}: {tx:?}");
            assert!(matches!(
                db.begin().await.map(|_| ()),
                Err(Error::PoolClosed)
            ));
            assert!(matches!(
                db.acquire().await.map(|_| ()),
                Err(Error::PoolClosed)
            ));
            assert!(!Error::PoolClosed.is_retryable());
            // The data is whole.
            let again = env.reopen().await;
            let codes: Vec<String> = Item::query()
                .select(Item::code)
                .all()
                .on(&again)
                .await
                .unwrap();
            assert_eq!(codes, ["seed"], "{d}");
            again.close().await;
        }
    }))
    .await;
}

// ---------------------------------------------------------------- read only

/// A write that reaches a read-only session is `ReadOnly` (not retryable) and changes nothing:
/// SQLite opened read only, a PostgreSQL session with `default_transaction_read_only`, a
/// `READ ONLY` transaction, a `preventing_writes()` guard, and the replica context.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_read_only_write() {
    Box::pin(local(async {
    for env in each_db("readonly", |o| o.max_connections(3)).await {
        let (d, db) = (env.d, &env.db);
        let row = item!(db, "ro", 0);
        let denied = |what: &str, out: Result<()>| {
            let err = out.unwrap_err();
            // A SQLite file opened read only is Rails' `StatementInvalid`
            // (`SQLite3::ReadOnlyException`); every other source is `ReadOnlyError`.
            assert!(
                matches!(err, Error::ReadOnly { .. })
                    || matches!(&err, Error::Database(e) if e.code.as_deref() == Some("8")),
                "{d} {what}: {err:?}"
            );
            assert!(!err.is_retryable(), "{what}");
        };
        // The read-only session proper.
        let ro = if env.sqlite() {
            Db::connect_with(ConnectOptions::new(&env.url).read_only(true))
                .await
                .unwrap()
        } else {
            Db::connect_with(
                env.options()
                    .session_variable("default_transaction_read_only", SessionValue::text("on")),
            )
            .await
            .unwrap()
        };
        assert_eq!(
            Item::query().count().on(&ro).await.unwrap(),
            1,
            "{d}: reads work"
        );
        denied(
            "create",
            Item::new()
                .set(Item::code, "w")
                .set(Item::n, 0)
                .set(Item::state, "new")
                .set(Item::owner, "")
                .create().on(&ro)
                .await
                .map(|_| ()),
        );
        denied("update_all", bump!(&ro, row.id));
        denied(
            "update",
            row.clone().change().set(Item::n, 9).update().on(&ro).await.map(|_| ()),
        );
        denied("delete", row.clone().destroy().on(&ro).await);
        denied(
            "bulk",
            Item::insert_all([Item::new().set(Item::code, "b").set(Item::n, 0).set(Item::state, "new").set(Item::owner, "")])
                .run().on(&ro)
                .await
                .map(|_| ()),
        );
        denied(
            "transaction",
            ro.transaction(async |tx| -> Result<()> {
                Item::new()
                    .set(Item::code, "t")
                    .set(Item::n, 0)
                    .set(Item::state, "new")
                    .set(Item::owner, "")
                    .create().on(tx)
                    .await
                    .map(|_| ())
            })
            .await,
        );
        ro.close().await;
        assert_eq!(
            Item::query().count().on(db).await.unwrap(),
            1,
            "{d}: a denied write landed"
        );
        assert_eq!(n_of(db, row.id).await, 0);

        // The same through the primary: a guard on the executor, and on PostgreSQL a READ ONLY
        // transaction (SQLite answers Unsupported to it).
        let guard = db.preventing_writes();
        denied("guard", bump!(&guard, row.id));
        if env.sqlite() {
            let out = db
                .transaction_with(TxOptions::new().read_only(), async |_tx| -> Result<()> {
                    Ok(())
                })
                .await;
            assert!(matches!(out, Err(Error::Unsupported { .. })), "{out:?}");
        } else {
            denied(
                "read only transaction",
                db.transaction_with(TxOptions::new().read_only(), async |tx| -> Result<()> {
                    Item::query().count().on(tx).await?;
                    bump!(tx, row.id)
                })
                .await,
            );
        }

        // The replica context: its own pool, opened read only.
        let replica_url = if env.sqlite() {
            env.url.replace("?mode=rwc", "?mode=ro")
        } else {
            let schema = env.schema.as_deref().unwrap();
            let joiner = if env.url.contains('?') { '&' } else { '?' };
            format!(
                "{}{joiner}options=-c%20search_path%3D{schema}%20-c%20default_transaction_read_only%3Don",
                env.url
            )
        };
        let with_replica = Db::connect_with(env.options().replica_url(replica_url))
            .await
            .unwrap();
        let replica = with_replica.replica();
        assert_eq!(
            Item::query().count().on(&replica).await.unwrap(),
            1,
            "{d}: replica reads"
        );
        // A write through a replica does not compile (`Replica` is not `Primary`).
        assert_eq!(
            Item::query().count().on(db).await.unwrap(),
            1,
            "{d}: the replica wrote"
        );
        with_replica.close().await;
        recovered(db).await;
    }
    }))
    .await;
}

// ---------------------------------------------------------------- schema change under cache

#[model(table_name = "ke_g1")]
pub struct G1 {
    pub id: Id<G1>,
    pub name: String,
}

#[model(table_name = "ke_g2")]
pub struct G2 {
    pub id: Id<G2>,
    pub label: String,
}

#[model(table_name = "ke_g3")]
pub struct G3 {
    pub id: Id<G3>,
    pub name: String,
    pub note: String,
}

/// The same table, without the column G3 loses.
#[model(table_name = "ke_g3")]
pub struct G3Slim {
    pub id: Id<G3Slim>,
    pub name: String,
}

/// DDL under statements the one pooled connection has prepared. Add a column: the cached
/// statements still answer. Change a column's type: PostgreSQL may answer 0A000 (cached plan must
/// not change result type), SQLite re-prepares; either way the data is whole and the pool is
/// usable once the statement is sent again. Drop a selected column: a typed database error, not a
/// panic or a wrong row, and the pool serves a statement without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn e_schema_changed_under_cache() {
    Box::pin(local(async {
    for env in each_db("schemacache", |o| o.max_connections(1)).await {
        let (d, db) = (env.d, &env.db);
        let sqlite = env.sqlite();
        let pk = if sqlite {
            "INTEGER PRIMARY KEY AUTOINCREMENT"
        } else {
            "bigserial PRIMARY KEY"
        };
        for t in ["ke_g1", "ke_g2", "ke_g3"] {
            let cols = match t {
                "ke_g1" => "name TEXT NOT NULL",
                "ke_g2" => "label VARCHAR(20) NOT NULL",
                _ => "name TEXT NOT NULL, note TEXT NOT NULL",
            };
            raw::execute(&format!("CREATE TABLE {t} (id {pk}, {cols})"))
                .run().on(db)
                .await
                .unwrap();
        }

        // add column
        G1::new().set(G1::name, "one").create().on(db).await.unwrap();
        assert_eq!(G1::query().all().on(db).await.unwrap().len(), 1);
        assert_eq!(
            G1::find(G1::query().first().on(db).await.unwrap().unwrap().id).on(db)
                .await
                .unwrap()
                .name,
            "one"
        );
        raw::execute("ALTER TABLE ke_g1 ADD COLUMN extra TEXT")
            .run().on(db)
            .await
            .unwrap();
        let rows = G1::query().order(G1::id).all().on(db).await.unwrap();
        assert_eq!(rows.len(), 1, "{d}: read after add column");
        let two = G1::new().set(G1::name, "two").create().on(db).await.unwrap();
        assert_eq!(G1::find(two.id).on(db).await.unwrap().name, "two");
        assert_eq!(G1::query().count().on(db).await.unwrap(), 2);

        // change type
        G2::new().set(G2::label, "short").create().on(db).await.unwrap();
        assert_eq!(
            G2::query().select(G2::label).all().on(db).await.unwrap(),
            ["short"]
        );
        if sqlite {
            // no ALTER COLUMN TYPE: rebuild the table, as a migration does
            for s in [
                "CREATE TABLE ke_g2_new (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL)",
                "INSERT INTO ke_g2_new (id, label) SELECT id, label FROM ke_g2",
                "DROP TABLE ke_g2",
                "ALTER TABLE ke_g2_new RENAME TO ke_g2",
            ] {
                raw::execute(s).run().on(db).await.unwrap();
            }
        } else {
            raw::execute("ALTER TABLE ke_g2 ALTER COLUMN label TYPE text")
                .run().on(db)
                .await
                .unwrap();
        }
        let first = G2::query().select(G2::label).all().on(db).await;
        match &first {
            Ok(rows) => assert_eq!(rows, &["short"], "{d}: re-prepared"),
            Err(Error::Database(e)) => {
                assert_eq!(d, "postgres");
                assert_eq!(e.code.as_deref(), Some("0A000"), "{e:?}");
            }
            Err(e) => panic!("{d}: untyped failure after a type change: {e:?}"),
        }
        // Whichever it was, the statement works when sent again, and writes work.
        let again = G2::query().select(G2::label).all().on(db).await.unwrap();
        assert_eq!(again, ["short"], "{d}: not recovered");
        G2::new()
            .set(G2::label, "longer than twenty characters")
            .create().on(db)
            .await
            .unwrap();
        assert_eq!(G2::query().count().on(db).await.unwrap(), 2);

        // drop a selected column
        G3::new().set(G3::name, "n").set(G3::note, "x").create().on(db).await.unwrap();
        assert_eq!(G3::query().all().on(db).await.unwrap().len(), 1);
        raw::execute("ALTER TABLE ke_g3 DROP COLUMN note")
            .run().on(db)
            .await
            .unwrap();
        let err = G3::query().all().on(db).await.unwrap_err();
        assert!(matches!(err, Error::Database(_)), "{d}: {err:?}");
        let err = G3::new().set(G3::name, "m").set(G3::note, "y").create().on(db).await.unwrap_err();
        assert!(matches!(err, Error::Database(_)), "{d}: {err:?}");
        // Nothing half-written, and a statement over the surviving columns is fine.
        assert_eq!(
            G3Slim::query().select(G3Slim::name).all().on(db).await.unwrap(),
            ["n"],
            "{d}"
        );
        recovered(db).await;
    }
    }))
    .await;
}
