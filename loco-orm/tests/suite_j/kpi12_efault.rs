//! Error injection, connection and server cells, PostgreSQL only,
//! through the scripted proxy of `faultproxy`: `conn.drop_before_stmt`, `conn.drop_mid_stmt`,
//! `conn.drop_mid_result`, `conn.drop_mid_tx`, `conn.drop_during_commit`, `conn.blackhole`,
//! `net.delay`, `server.restart`, `server.down`. Each test runs a read, a write and a
//! transaction (a bulk write where the cell lists it) and asserts: the error is a typed
//! `Error::ConnectionLost { phase }` or `Error::PoolTimeout`, the operation ends within its
//! bound, no partial rows remain, and the pool serves the next operation. Each test has its
//! own schema `ke_<name>` (through the `search_path` session variable). Needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "../faultproxy/mod.rs"]
mod faultproxy;

use std::time::{Duration, Instant};

use faultproxy::{Mode, Proxy};
use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, SessionValue};

#[model(table_name = "ke_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub blob: Option<String>,
}

/// A statement that runs longer than this is a hang.
const BOUND: Duration = Duration::from_secs(5);

struct Rig {
    /// Straight to the server: what is really stored.
    direct: Db,
    /// Through the proxy: the pool under test.
    through: Db,
    proxy: Proxy,
}

/// Schema `ke_<name>` with `ke_items`; a trigger makes the `blob` of a row named `big*` 4 MB, so
/// a statement that returns it has a result of many packets.
async fn rig(name: &str, options: impl FnOnce(ConnectOptions) -> ConnectOptions) -> Option<Rig> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("kpi12_efault: ORM_PG_URL is not set; {name} skipped");
        return None;
    };
    let schema = format!("ke_{name}");
    let admin = Db::connect(&url).await.unwrap();
    for sql in [
        format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
        format!("CREATE SCHEMA {schema}"),
    ] {
        raw::execute(&sql).run().on(&admin).await.unwrap();
    }
    let with_path = |u: &str| {
        ConnectOptions::new(u).session_variable("search_path", SessionValue::Text(schema.clone()))
    };
    let direct = Db::connect_with(with_path(&url).max_connections(2))
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE ke_items (id bigserial PRIMARY KEY, name text NOT NULL, blob text)",
        "CREATE FUNCTION ke_big() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN \
         IF NEW.name LIKE 'big%' THEN NEW.blob := repeat('z', 4000000); END IF; \
         RETURN NEW; END $$",
        "CREATE TRIGGER ke_big BEFORE INSERT ON ke_items FOR EACH ROW EXECUTE FUNCTION ke_big()",
    ] {
        raw::execute(sql).run().on(&direct).await.unwrap();
    }
    Item::new()
        .set(Item::name, "seed")
        .create()
        .on(&direct)
        .await
        .unwrap();
    let (proxy, via) = Proxy::start(&url).await;
    let through = Db::connect_with(options(with_path(&via))).await.unwrap();
    let rig = Rig {
        direct,
        through,
        proxy,
    };
    // The pool under test holds a live connection through the proxy before any fault.
    assert_eq!(names(&rig.through).await.unwrap(), ["seed"]);
    Some(rig)
}

/// The names stored, in id order.
async fn names(db: &Db) -> Result<Vec<String>> {
    Item::query()
        .order(Item::id)
        .select(Item::name)
        .all()
        .on(db)
        .await
}

/// A read whose bind carries `mark` (a cut can key on it).
async fn read_marked(db: &Db, mark: &str) -> Result<Vec<String>> {
    Item::query()
        .filter(Item::name.eq(mark))
        .select(Item::name)
        .all()
        .on(db)
        .await
}

async fn tx_pair(db: &Db, a: &str, b: &str) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        Item::new().set(Item::name, a).create().on(tx).await?;
        Item::new().set(Item::name, b).create().on(tx).await?;
        Ok(())
    })
    .await
}

/// A bulk write of `n` rows named `<prefix>-<i>` in one transaction.
async fn bulk(db: &Db, prefix: &str, n: usize) -> Result<()> {
    let rows: Vec<_> = (0..n)
        .map(|i| Item::new().set(Item::name, format!("{prefix}-{i}")))
        .collect();
    Item::insert_all(rows).run().on(db).await.map(|_| ())
}

fn lost(err: &Error, phases: &[Phase]) -> bool {
    matches!(err, Error::ConnectionLost { phase } if phases.contains(phase))
}

/// No connection could be opened, and the error says so: never a full pool, which this is not.
const fn unreachable(err: &Error) -> bool {
    matches!(err, Error::ConnectionNotEstablished(_))
}

/// An operation under `BOUND`; its result and how long it took.
async fn timed<T>(what: &str, op: impl IntoFuture<Output = Result<T>>) -> Result<T> {
    let started = Instant::now();
    let out = tokio::time::timeout(BOUND * 2, op)
        .await
        .unwrap_or_else(|_| panic!("{what}: hung past {:?}", BOUND * 2));
    assert!(started.elapsed() < BOUND, "{what}: {:?}", started.elapsed());
    out
}

/// The pool serves a read, a write and a transaction within the bound, and what they stored is
/// what the server holds. Appends `ok`, `ok-a`, `ok-b` to `kept`.
async fn recovered(r: &Rig, kept: &mut Vec<String>) {
    r.proxy.pass();
    let mut last = None;
    for _ in 0..10 {
        match timed("recovery read", names(&r.through)).await {
            Ok(rows) => {
                assert_eq!(rows, *kept, "rows after recovery");
                last = None;
                break;
            }
            Err(e) => {
                last = Some(e);
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
    }
    assert!(last.is_none(), "the pool never recovered: {last:?}");
    timed(
        "recovery write",
        Item::new().set(Item::name, "ok").create().on(&r.through),
    )
    .await
    .unwrap();
    timed("recovery tx", tx_pair(&r.through, "ok-a", "ok-b"))
        .await
        .unwrap();
    kept.extend(["ok", "ok-a", "ok-b"].map(String::from));
    assert_eq!(names(&r.direct).await.unwrap(), *kept);
}

fn kept(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|s| (*s).to_owned()).collect()
}

// ---------------------------------------------------------------------------------------

/// `conn.drop_before_stmt`: the idle pooled connection is closed before the next statement is
/// sent. Nothing reached the server: a read, a write and a transaction either run on a
/// replacement connection or fail with `ConnectionLost` that is retryable and applied
/// nothing; a retry then lands.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_conn_drop_before_stmt() {
    let Some(r) = rig("drop_before", |o| o.max_connections(1)).await else {
        return;
    };
    let mut kept = kept(&["seed"]);
    for round in 0..3 {
        // Read.
        r.proxy.close_all();
        tokio::time::sleep(Duration::from_millis(150)).await;
        match timed("read", names(&r.through)).await {
            Ok(rows) => assert_eq!(rows, kept),
            Err(e) => assert!(
                lost(&e, &[Phase::BeforeSend]) && e.is_retryable(),
                "round {round} read: {e:?}"
            ),
        }
        // Write: the connection is gone, so the one statement cannot have been applied.
        r.proxy.close_all();
        tokio::time::sleep(Duration::from_millis(150)).await;
        let w = format!("w{round}");
        match timed(
            "write",
            Item::new().set(Item::name, &w).create().on(&r.through),
        )
        .await
        {
            Ok(_) => kept.push(w),
            Err(e) => {
                assert!(
                    lost(&e, &[Phase::BeforeSend, Phase::AutocommitWrite]),
                    "round {round} write: {e:?}"
                );
                assert_eq!(names(&r.direct).await.unwrap(), kept, "partial write");
            }
        }
        // Transaction: both rows or none.
        r.proxy.close_all();
        tokio::time::sleep(Duration::from_millis(150)).await;
        let (a, b) = (format!("t{round}a"), format!("t{round}b"));
        match timed("tx", tx_pair(&r.through, &a, &b)).await {
            Ok(()) => kept.extend([a, b]),
            Err(e) => {
                // The lazy BEGIN goes out with the first statement; a dead connection there
                // is `BeforeSend` or `InTransaction` (retry the block), never `AutocommitWrite`.
                assert!(
                    lost(&e, &[Phase::BeforeSend, Phase::InTransaction]),
                    "round {round} tx: {e:?}"
                );
                assert_eq!(names(&r.direct).await.unwrap(), kept, "partial tx");
            }
        }
        recovered(&r, &mut kept).await;
    }
}

/// `conn.drop_mid_stmt`: the statement is fully sent, the connection is cut before its
/// completion. A read is `ConnectionLost{BeforeSend}` (nothing to undo), an autocommit write
/// `AutocommitWrite` (outcome unknown, not retryable; the row is there or not, never half),
/// a transaction `InTransaction` (retryable) with none of its rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_conn_drop_mid_stmt() {
    let Some(r) = rig("drop_mid_stmt", |o| o.max_connections(1)).await else {
        return;
    };
    let mut kept = kept(&["seed"]);
    let cut = |pattern: &'static [u8], forward| Mode::CutOn { pattern, forward };

    // Read.
    r.proxy.mode(cut(b"MIDSTMT-READ", true));
    let e = timed("read", read_marked(&r.through, "MIDSTMT-READ"))
        .await
        .unwrap_err();
    assert!(lost(&e, &[Phase::BeforeSend]) && e.is_retryable(), "{e:?}");
    recovered(&r, &mut kept).await;

    // Write: the server applied it, the client never heard.
    r.proxy.mode(cut(b"MIDSTMT-WRITE", true));
    let e = timed(
        "write",
        Item::new()
            .set(Item::name, "MIDSTMT-WRITE")
            .create()
            .on(&r.through),
    )
    .await
    .unwrap_err();
    assert!(
        lost(&e, &[Phase::AutocommitWrite]) && e.outcome_unknown() && !e.is_retryable(),
        "{e:?}"
    );
    let stored = names(&r.direct).await.unwrap();
    let applied = stored.iter().filter(|n| *n == "MIDSTMT-WRITE").count();
    assert_eq!(
        applied, 1,
        "the sent write was applied exactly once: {stored:?}"
    );
    kept.push("MIDSTMT-WRITE".into());
    recovered(&r, &mut kept).await;

    // Transaction: cut at its second statement; the first goes with it.
    r.proxy.pass();
    let e = timed("tx", async {
        r.through
            .transaction::<_, _, Error>(async |tx| {
                Item::new()
                    .set(Item::name, "MIDSTMT-TXA")
                    .create()
                    .on(tx)
                    .await?;
                r.proxy.mode(cut(b"MIDSTMT-TXB", true));
                Item::new()
                    .set(Item::name, "MIDSTMT-TXB")
                    .create()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await
    })
    .await
    .unwrap_err();
    assert!(
        lost(&e, &[Phase::InTransaction]) && e.is_retryable(),
        "{e:?}"
    );
    assert_eq!(names(&r.direct).await.unwrap(), kept, "partial transaction");
    recovered(&r, &mut kept).await;

    // Bulk write: one multi-row statement cut after it was sent; all rows or none.
    r.proxy.mode(cut(b"MIDSTMT-BULK-0", true));
    let e = timed("bulk", bulk(&r.through, "MIDSTMT-BULK", 50))
        .await
        .unwrap_err();
    assert!(
        lost(&e, &[Phase::AutocommitWrite, Phase::InTransaction]),
        "{e:?}"
    );
    let n = names(&r.direct)
        .await
        .unwrap()
        .iter()
        .filter(|n| n.starts_with("MIDSTMT-BULK"))
        .count();
    assert!(n == 0 || n == 50, "partial bulk write: {n} of 50");
    if n == 50 {
        kept.extend((0..50).map(|i| format!("MIDSTMT-BULK-{i}")));
    }
    recovered(&r, &mut kept).await;
}

/// `conn.drop_mid_result`: the connection is cut after part of a 4 MB result arrived (the
/// proxy slows every packet, then ends the connection while the rows are on the wire). The
/// read is `ConnectionLost`; a write whose `RETURNING` row is the big one is
/// `ConnectionLost` and leaves the row there or not, never half; the pool recovers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_conn_drop_mid_result() {
    let Some(r) = rig("drop_mid_result", |o| o.max_connections(1)).await else {
        return;
    };
    let mut kept = kept(&["seed"]);
    Item::new()
        .set(Item::name, "big-read")
        .create()
        .on(&r.direct)
        .await
        .unwrap();
    kept.push("big-read".into());

    // Read: the big row, cut 600 ms into a transfer that would take seconds.
    r.proxy.mode(Mode::Delay(Duration::from_millis(50)));
    let started = Instant::now();
    let (out, ()) = tokio::join!(
        Item::query()
            .filter(Item::name.eq("big-read"))
            .all()
            .on(&r.through),
        async {
            tokio::time::sleep(Duration::from_millis(600)).await;
            r.proxy.close_all();
        }
    );
    let e = out.unwrap_err();
    assert!(
        started.elapsed() < BOUND,
        "read hung: {:?}",
        started.elapsed()
    );
    assert!(
        started.elapsed() >= Duration::from_millis(500),
        "the cut came before the result started"
    );
    assert!(lost(&e, &[Phase::BeforeSend]) && e.is_retryable(), "{e:?}");
    recovered(&r, &mut kept).await;

    // Write with a big RETURNING row.
    r.proxy.mode(Mode::Delay(Duration::from_millis(50)));
    let started = Instant::now();
    let (out, ()) = tokio::join!(
        Item::new()
            .set(Item::name, "big-write")
            .create()
            .on(&r.through),
        async {
            tokio::time::sleep(Duration::from_millis(600)).await;
            r.proxy.close_all();
        }
    );
    let e = out.unwrap_err();
    assert!(
        started.elapsed() < BOUND,
        "write hung: {:?}",
        started.elapsed()
    );
    assert!(
        lost(&e, &[Phase::AutocommitWrite]) && e.outcome_unknown(),
        "{e:?}"
    );
    r.proxy.pass();
    let n = names(&r.direct)
        .await
        .unwrap()
        .iter()
        .filter(|n| *n == "big-write")
        .count();
    assert!(n <= 1, "{n} copies of one write");
    if n == 1 {
        kept.push("big-write".into());
    }
    recovered(&r, &mut kept).await;
}

/// `conn.drop_mid_tx`: the connection is cut between two statements of an open transaction,
/// after statement i of 3, for every i. The next statement (or the commit) is
/// `ConnectionLost{InTransaction}`, retryable, and none of the rows of the block remain. Also
/// a bulk write inside the transaction.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_conn_drop_mid_tx() {
    let Some(r) = rig("drop_mid_tx", |o| o.max_connections(1)).await else {
        return;
    };
    let mut kept = kept(&["seed"]);
    for i in 1..=3usize {
        let e = timed("tx", async {
            r.through
                .transaction::<_, _, Error>(async |tx| {
                    for s in 1..=3usize {
                        Item::new()
                            .set(Item::name, format!("midtx-{i}-{s}"))
                            .create()
                            .on(tx)
                            .await?;
                        if s == i {
                            r.proxy.close_all();
                            tokio::time::sleep(Duration::from_millis(150)).await;
                        }
                    }
                    Ok(())
                })
                .await
        })
        .await
        .unwrap_err();
        // After the last statement the next message is the COMMIT.
        let phases: &[Phase] = if i == 3 {
            &[Phase::InTransaction, Phase::Commit]
        } else {
            &[Phase::InTransaction]
        };
        assert!(lost(&e, phases), "cut after statement {i}: {e:?}");
        if i < 3 {
            assert!(e.is_retryable(), "{e:?}");
        }
        assert_eq!(names(&r.direct).await.unwrap(), kept, "cut after {i}");
        recovered(&r, &mut kept).await;
    }
    // A bulk write in a block, cut after the block's first statement.
    let e = timed("bulk in tx", async {
        r.through
            .transaction::<_, _, Error>(async |tx| {
                Item::new()
                    .set(Item::name, "midtx-bulk-first")
                    .create()
                    .on(tx)
                    .await?;
                r.proxy.close_all();
                tokio::time::sleep(Duration::from_millis(150)).await;
                let rows: Vec<_> = (0..40)
                    .map(|i| Item::new().set(Item::name, format!("midtx-bulk-{i}")))
                    .collect();
                Item::insert_all(rows).run().on(tx).await?;
                Ok(())
            })
            .await
    })
    .await
    .unwrap_err();
    assert!(
        lost(&e, &[Phase::InTransaction]) && e.is_retryable(),
        "{e:?}"
    );
    assert_eq!(names(&r.direct).await.unwrap(), kept, "partial bulk");
    recovered(&r, &mut kept).await;
}

/// `conn.drop_during_commit`: the connection is cut after COMMIT is sent and before its reply.
/// The error is `ConnectionLost{Commit}` (outcome unknown, not retryable). With the COMMIT
/// delivered the whole block is stored, with it dropped nothing is: never one row of two.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_conn_drop_during_commit() {
    let Some(r) = rig("drop_commit", |o| o.max_connections(1)).await else {
        return;
    };
    let mut kept = kept(&["seed"]);
    for (forward, tag) in [(true, "fwd"), (false, "drop")] {
        // Transaction.
        let (a, b) = (format!("c-{tag}-a"), format!("c-{tag}-b"));
        let e = timed("tx", async {
            r.through
                .transaction::<_, _, Error>(async |tx| {
                    Item::new().set(Item::name, &a).create().on(tx).await?;
                    Item::new().set(Item::name, &b).create().on(tx).await?;
                    r.proxy.mode(Mode::CutOn {
                        pattern: b"COMMIT",
                        forward,
                    });
                    Ok(())
                })
                .await
        })
        .await
        .unwrap_err();
        assert!(
            lost(&e, &[Phase::Commit]) && e.outcome_unknown() && !e.is_retryable(),
            "{tag}: {e:?}"
        );
        if forward {
            kept.extend([a, b]);
        }
        assert_eq!(
            names(&r.direct).await.unwrap(),
            kept,
            "{tag}: tx half applied"
        );
        recovered(&r, &mut kept).await;

        // Bulk write in a block.
        let e = timed("bulk", async {
            r.through
                .transaction::<_, _, Error>(async |tx| {
                    let rows: Vec<_> = (0..30)
                        .map(|i| Item::new().set(Item::name, format!("cb-{tag}-{i}")))
                        .collect();
                    Item::insert_all(rows).run().on(tx).await?;
                    r.proxy.mode(Mode::CutOn {
                        pattern: b"COMMIT",
                        forward,
                    });
                    Ok(())
                })
                .await
        })
        .await
        .unwrap_err();
        assert!(
            lost(&e, &[Phase::Commit]) && e.outcome_unknown(),
            "{tag}: {e:?}"
        );
        if forward {
            kept.extend((0..30).map(|i| format!("cb-{tag}-{i}")));
        }
        assert_eq!(
            names(&r.direct).await.unwrap(),
            kept,
            "{tag}: bulk half applied"
        );
        recovered(&r, &mut kept).await;
    }
    // A read has no commit to lose: it is untouched by the same pattern.
    r.proxy.mode(Mode::CutOn {
        pattern: b"COMMIT",
        forward: true,
    });
    assert_eq!(names(&r.through).await.unwrap(), kept);
    r.proxy.pass();
}

/// `conn.blackhole`: packets are discarded, no reset. With a 2 s client deadline every
/// operation ends within 5 s with `ConnectionLost` (a new connection into the blackhole may
/// instead end by the acquire timeout: `ConnectionNotEstablished`), nothing is stored, and once the path
/// heals the pool serves again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_conn_blackhole() {
    let Some(r) = rig("blackhole", |o| {
        o.max_connections(1)
            .acquire_timeout(Duration::from_secs(2))
            .client_timeout(Duration::from_secs(2))
    })
    .await
    else {
        return;
    };
    let mut kept = kept(&["seed"]);
    let typed = |e: &Error| {
        lost(
            e,
            &[
                Phase::BeforeSend,
                Phase::InTransaction,
                Phase::AutocommitWrite,
            ],
        ) || unreachable(e)
    };

    // Read on the live connection, then write, then transaction, all into the blackhole.
    r.proxy.mode(Mode::Blackhole);
    let e = timed("read", names(&r.through)).await.unwrap_err();
    assert!(lost(&e, &[Phase::BeforeSend]) || unreachable(&e), "{e:?}");
    let e = timed(
        "write",
        Item::new().set(Item::name, "bh-w").create().on(&r.through),
    )
    .await
    .unwrap_err();
    assert!(typed(&e), "{e:?}");
    let e = timed("tx", tx_pair(&r.through, "bh-a", "bh-b"))
        .await
        .unwrap_err();
    assert!(typed(&e), "{e:?}");
    let e = timed("bulk", bulk(&r.through, "bh-bulk", 20))
        .await
        .unwrap_err();
    assert!(typed(&e), "{e:?}");

    // The path heals; the sockets that sat in the blackhole are reset (a connect that was
    // swallowed by it would otherwise hold the pool's one slot).
    r.proxy.pass();
    r.proxy.close_all();
    // Then the blackhole falls in the middle of a transaction.
    recovered(&r, &mut kept).await;
    let e = timed("tx mid", async {
        r.through
            .transaction::<_, _, Error>(async |tx| {
                Item::new()
                    .set(Item::name, "bh-mid-a")
                    .create()
                    .on(tx)
                    .await?;
                r.proxy.mode(Mode::Blackhole);
                Item::new()
                    .set(Item::name, "bh-mid-b")
                    .create()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await
    })
    .await
    .unwrap_err();
    assert!(typed(&e), "{e:?}");

    // Heal. Nothing was stored; the stuck sockets are cleared.
    r.proxy.pass();
    r.proxy.close_all();
    assert_eq!(
        names(&r.direct).await.unwrap(),
        kept,
        "rows stored through a blackhole"
    );
    recovered(&r, &mut kept).await;
}

/// `net.delay`: 200 ms per message in both directions. Slower, never an error, and every
/// result and row is right.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_net_delay() {
    let Some(r) = rig("delay", |o| o.max_connections(2)).await else {
        return;
    };
    let mut kept = kept(&["seed"]);
    r.proxy.mode(Mode::Delay(Duration::from_millis(200)));

    let started = Instant::now();
    assert_eq!(names(&r.through).await.unwrap(), kept);
    assert!(
        started.elapsed() >= Duration::from_millis(200),
        "the proxy added no delay: {:?}",
        started.elapsed()
    );
    Item::new()
        .set(Item::name, "d-w")
        .create()
        .on(&r.through)
        .await
        .unwrap();
    tx_pair(&r.through, "d-a", "d-b").await.unwrap();
    bulk(&r.through, "d-bulk", 20).await.unwrap();
    kept.extend(["d-w", "d-a", "d-b"].map(String::from));
    kept.extend((0..20).map(|i| format!("d-bulk-{i}")));
    assert_eq!(names(&r.direct).await.unwrap(), kept);
    assert_eq!(names(&r.through).await.unwrap(), kept);

    // A fresh connection (the handshake is delayed too) works as well.
    let (a, b) = tokio::join!(names(&r.through), Item::query().count().on(&r.through));
    assert_eq!(a.unwrap(), kept);
    assert_eq!(b.unwrap(), i64::try_from(kept.len()).unwrap());
    recovered(&r, &mut kept).await;
}

/// Every session of the pool under test, ended the way a restarting server ends them (the
/// backend gets 57P01). Watched by `application_name`, so other tests' sessions are safe.
async fn terminate_sessions(r: &Rig, application: &str) {
    let (n,): (i64,) = raw::query(
        "SELECT count(*) FROM (SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
         WHERE application_name = $1 AND pid <> pg_backend_pid()) s",
    )
    .bind(application.to_owned())
    .one()
    .on(&r.direct)
    .await
    .unwrap();
    assert!(n >= 1, "no session of {application} to end");
    tokio::time::sleep(Duration::from_millis(150)).await;
}

/// `server.restart`: every backend is terminated (57P01) and then the endpoint refuses for
/// 2 s. A transaction in flight is `ConnectionLost{InTransaction}` with none of its rows;
/// during the refusal a read, a write and a transaction end typed (`ConnectionLost` or
/// `PoolTimeout`) within the bound and store nothing; after it the pool recovers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_server_restart() {
    let app = "ke_restart_app";
    let Some(r) = rig("restart", |o| {
        o.max_connections(2)
            .acquire_timeout(Duration::from_secs(2))
            .session_variable("application_name", SessionValue::Text(app.into()))
    })
    .await
    else {
        return;
    };
    let mut kept = kept(&["seed"]);
    let typed = |e: &Error| {
        lost(
            e,
            &[
                Phase::BeforeSend,
                Phase::InTransaction,
                Phase::AutocommitWrite,
            ],
        ) || unreachable(e)
    };

    // In flight: the backend ends under an open transaction.
    let e = timed("tx in flight", async {
        r.through
            .transaction::<_, _, Error>(async |tx| {
                Item::new().set(Item::name, "rs-a").create().on(tx).await?;
                terminate_sessions(&r, app).await;
                Item::new().set(Item::name, "rs-b").create().on(tx).await?;
                Ok(())
            })
            .await
    })
    .await
    .unwrap_err();
    assert!(
        lost(&e, &[Phase::InTransaction]) && e.is_retryable(),
        "{e:?}"
    );
    assert_eq!(names(&r.direct).await.unwrap(), kept, "partial tx");

    // The next call meets the dead pooled connection: it is replaced or fails typed.
    // (The other pooled session was ended too: its first use is the typed, retryable loss.)
    let mut warm = timed("warm", names(&r.through)).await;
    if let Err(e) = &warm {
        assert!(lost(e, &[Phase::BeforeSend]) && e.is_retryable(), "{e:?}");
        warm = timed("warm again", names(&r.through)).await;
    }
    assert_eq!(warm.unwrap(), kept);
    terminate_sessions(&r, app).await;
    match timed("read after terminate", names(&r.through)).await {
        Ok(rows) => assert_eq!(rows, kept),
        Err(e) => assert!(lost(&e, &[Phase::BeforeSend]) && e.is_retryable(), "{e:?}"),
    }
    recovered(&r, &mut kept).await;

    // Terminate everything, then refuse for 2 s.
    terminate_sessions(&r, app).await;
    r.proxy.stop();
    let down = Instant::now();
    let e = timed("read", names(&r.through)).await.unwrap_err();
    assert!(typed(&e), "read: {e:?}");
    let e = timed(
        "write",
        Item::new().set(Item::name, "rs-w").create().on(&r.through),
    )
    .await
    .unwrap_err();
    assert!(typed(&e), "write: {e:?}");
    let e = timed("tx", tx_pair(&r.through, "rs-ta", "rs-tb"))
        .await
        .unwrap_err();
    assert!(typed(&e), "tx: {e:?}");
    assert_eq!(
        names(&r.direct).await.unwrap(),
        kept,
        "rows stored while down"
    );
    if let Some(left) = Duration::from_secs(2).checked_sub(down.elapsed()) {
        tokio::time::sleep(left).await;
    }
    r.proxy.restart().await;
    recovered(&r, &mut kept).await;
}

/// `server.down`: connections are refused for longer than the 2 s acquire timeout. Every
/// operation ends with a typed error (`ConnectionNotEstablished` or `ConnectionLost`) at once,
/// without using up the acquire timeout, stores nothing, and the pool serves again when the
/// server is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e_server_down() {
    let Some(r) = rig("down", |o| {
        o.max_connections(1).acquire_timeout(Duration::from_secs(2))
    })
    .await
    else {
        return;
    };
    let mut kept = kept(&["seed"]);
    r.proxy.stop();
    let down = Instant::now();

    let e = timed("read", names(&r.through)).await.unwrap_err();
    assert!(
        unreachable(&e) || lost(&e, &[Phase::BeforeSend]),
        "read: {e:?}"
    );
    let e = timed(
        "write",
        Item::new().set(Item::name, "dn-w").create().on(&r.through),
    )
    .await
    .unwrap_err();
    assert!(
        unreachable(&e) || lost(&e, &[Phase::BeforeSend]),
        "write: {e:?}"
    );
    let e = timed("tx", tx_pair(&r.through, "dn-a", "dn-b"))
        .await
        .unwrap_err();
    assert!(
        unreachable(&e) || lost(&e, &[Phase::BeforeSend]),
        "tx: {e:?}"
    );
    let e = timed("bulk", bulk(&r.through, "dn-bulk", 20))
        .await
        .unwrap_err();
    assert!(
        unreachable(&e) || lost(&e, &[Phase::BeforeSend]),
        "bulk: {e:?}"
    );
    assert!(
        down.elapsed() < Duration::from_secs(2),
        "a refused connection was waited for: {:?}",
        down.elapsed()
    );
    assert_eq!(
        names(&r.direct).await.unwrap(),
        kept,
        "rows stored while down"
    );
    if let Some(left) = Duration::from_secs(5).checked_sub(down.elapsed()) {
        tokio::time::sleep(left).await;
    }
    r.proxy.restart().await;
    recovered(&r, &mut kept).await;
}
