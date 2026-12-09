//! KPI 15, network faults through the in-process fault proxy (D628). Cut during COMMIT (the
//! server applies it or not; the error says the outcome is unknown), cut mid statement, a
//! server restart, and a delayed network. Same pass criteria as `kpi15_faults`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

mod faultproxy;

use std::time::{Duration, Instant};

use faultproxy::{Mode, Proxy};
use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

const BOUND: Duration = Duration::from_secs(10);

struct Rig {
    proxy: Proxy,
    through: Db,
    direct: Db,
}

async fn rig(table: &str) -> Option<Rig> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("kpi15_proxy: ORM_PG_URL is not set; skipped");
        return None;
    };
    let direct = Db::connect_with(ConnectOptions::new(&url).max_connections(2))
        .await
        .unwrap();
    raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
        .run(&direct)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE {table} (id bigint PRIMARY KEY, n bigint NOT NULL)"
    ))
    .run(&direct)
    .await
    .unwrap();
    let (proxy, via) = Proxy::start(&url).await;
    let through = Db::connect_with(ConnectOptions::new(&via).max_connections(1))
        .await
        .unwrap();
    Some(Rig {
        proxy,
        through,
        direct,
    })
}

async fn count(db: &Db, table: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT count(*) FROM {table}"))
        .one(db)
        .await
        .unwrap()
        .0
}

/// The pool serves a fresh query within 5 s and nothing is idle in a transaction.
async fn recovered(through: &Db, direct: &Db) {
    let one = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i32,)>("SELECT 1").one(through),
    )
    .await
    .expect("the pool hung")
    .unwrap();
    assert_eq!(one.0, 1);
    let mut left = -1;
    for _ in 0..40 {
        left = raw::query::<(i64,)>(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
             AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid()",
        )
        .one(direct)
        .await
        .unwrap()
        .0;
        if left == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{left} sessions left idle in a transaction");
}

async fn insert_in_tx(through: &Db) -> Result<(), Error> {
    through
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO kp_commit VALUES (1, 1)")
                .run(tx)
                .await?;
            Ok(())
        })
        .await
}

/// A cut during COMMIT after the server got it: applied, and the client is told the outcome
/// is unknown (never a plain success, never "not applied").
#[tokio::test]
async fn cut_during_commit_after_forwarding_is_unknown_and_applied() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"COMMIT",
        forward: true,
    });
    let started = Instant::now();
    let err = insert_in_tx(&r.through).await.unwrap_err();
    assert!(started.elapsed() < BOUND, "hung");
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::Commit
            }
        ),
        "{err:?}"
    );
    assert!(err.outcome_unknown() && !err.is_retryable(), "{err:?}");
    r.proxy.pass();
    // The server applied it (state `either` allows this).
    assert_eq!(count(&r.direct, "kp_commit").await, 1);
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}

/// A cut during COMMIT before the server got it: not applied, same error.
#[tokio::test]
async fn cut_during_commit_before_forwarding_is_unknown_and_not_applied() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"COMMIT",
        forward: false,
    });
    let err = insert_in_tx(&r.through).await.unwrap_err();
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::Commit
            }
        ),
        "{err:?}"
    );
    assert!(err.outcome_unknown());
    r.proxy.pass();
    assert_eq!(count(&r.direct, "kp_commit").await, 0);
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}

/// A cut in the middle of a statement inside a transaction: typed, retryable, nothing applied.
#[tokio::test]
async fn cut_mid_statement_in_a_transaction_applies_nothing() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"INSERT",
        forward: false,
    });
    let err = insert_in_tx(&r.through).await.unwrap_err();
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
    r.proxy.pass();
    assert_eq!(count(&r.direct, "kp_commit").await, 0);
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}

/// An autocommit write cut after the server got it: applied, outcome unknown, not retryable.
#[tokio::test]
async fn cut_mid_autocommit_write_is_unknown() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"INSERT",
        forward: true,
    });
    let err = raw::execute("INSERT INTO kp_commit VALUES (1, 1)")
        .run(&r.through)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::AutocommitWrite
            }
        ),
        "{err:?}"
    );
    assert!(err.outcome_unknown() && !err.is_retryable());
    r.proxy.pass();
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}

/// A read cut mid result: typed, retryable, then the pool serves again.
#[tokio::test]
async fn cut_mid_read_is_typed_and_retryable() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"SELECT count",
        forward: true,
    });
    let err = raw::query::<(i64,)>("SELECT count(*) FROM kp_commit")
        .one(&r.through)
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::ConnectionLost { .. }) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}

/// The server goes away and comes back: statements fail typed while it is down, and the pool
/// serves a fresh query within 5 s of it accepting again.
#[tokio::test]
async fn server_restart_recovers_within_five_seconds() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    assert_eq!(count(&r.through, "kp_commit").await, 0);
    r.proxy.stop();
    let started = Instant::now();
    let err = raw::query::<(i64,)>("SELECT count(*) FROM kp_commit")
        .one(&r.through)
        .await
        .unwrap_err();
    assert!(started.elapsed() < BOUND, "hung");
    assert!(
        matches!(err, Error::ConnectionLost { .. } | Error::PoolTimeout),
        "{err:?}"
    );
    assert!(err.is_retryable());
    r.proxy.restart().await;
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}

/// A slow network is not a failure: every statement succeeds with the right data.
#[tokio::test]
async fn delayed_network_succeeds() {
    let Some(r) = rig("kp_commit").await else {
        return;
    };
    r.proxy.mode(Mode::Delay(Duration::from_millis(150)));
    insert_in_tx(&r.through).await.unwrap();
    assert_eq!(count(&r.through, "kp_commit").await, 1);
    r.proxy.pass();
    recovered(&r.through, &r.direct).await;
    raw::execute("DROP TABLE kp_commit")
        .run(&r.direct)
        .await
        .unwrap();
}
