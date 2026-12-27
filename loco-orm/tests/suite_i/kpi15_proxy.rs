//! Network faults through the in-process fault proxy. Cut during COMMIT (the
//! server applies it or not; the error says the outcome is unknown), cut mid statement, a
//! server restart, and a delayed network. Same pass criteria as `kpi15_faults`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "../faultproxy/mod.rs"]
mod faultproxy;
use crate::scratch;

use std::time::{Duration, Instant};

use faultproxy::{Mode, Proxy};
use loco_orm::error::Phase;
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

const BOUND: Duration = Duration::from_secs(10);

struct Rig {
    proxy: Proxy,
    through: Db,
    direct: Db,
    /// The `application_name` of every session this test opens (both pools).
    tag: String,
}

/// `url` with every session it opens named `tag`, so a check sees this test's sessions only:
/// the tests of this binary run at once, and the blackhole ones hold a server session idle in
/// a transaction on purpose until their deadline.
fn tagged(url: &str, tag: &str) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}application_name={tag}")
}

async fn rig(table: &str) -> Option<Rig> {
    rig_with(table, None).await
}

async fn rig_with(table: &str, deadline: Option<Duration>) -> Option<Rig> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("kpi15_proxy: ORM_PG_URL is not set; skipped");
        return None;
    };
    let tag = format!("kpi15_{table}");
    let url = tagged(&url, &tag);
    let direct = Db::connect_with(ConnectOptions::new(&url).max_connections(2))
        .await
        .unwrap();
    raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
        .run()
        .on(&direct)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE {table} (id bigint PRIMARY KEY, n bigint NOT NULL)"
    ))
    .run()
    .on(&direct)
    .await
    .unwrap();
    let (proxy, via) = Proxy::start(&url).await;
    let mut options = ConnectOptions::new(&via).max_connections(1);
    if let Some(d) = deadline {
        options = options.client_timeout(d);
    }
    let through = Db::connect_with(options).await.unwrap();
    Some(Rig {
        proxy,
        through,
        direct,
        tag,
    })
}

async fn count(db: &Db, table: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT count(*) FROM {table}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

/// The pool serves a fresh query within 5 s and none of this test's sessions (`tag`) is idle
/// in a transaction.
async fn recovered(through: &Db, direct: &Db, tag: &str) {
    let one = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i32,)>("SELECT 1").one().on(through),
    )
    .await
    .expect("the pool hung");
    let one = one.unwrap();
    assert_eq!(one.0, 1);
    let mut left = -1;
    for _ in 0..40 {
        left = idle_in_transaction(direct, tag).await;
        if left == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{left} sessions left idle in a transaction");
}

/// This test's sessions (`tag`) idle in a transaction, seen from `direct`.
async fn idle_in_transaction(direct: &Db, tag: &str) -> i64 {
    raw::query::<(i64,)>(&format!(
        "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
         AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid() \
         AND application_name = '{tag}'"
    ))
    .one()
    .on(direct)
    .await
    .unwrap()
    .0
}

async fn insert_in_tx(through: &Db, table: &str) -> Result<(), Error> {
    through
        .transaction::<_, _, Error>(async |tx| {
            raw::execute(&format!("INSERT INTO {table} VALUES (1, 1)"))
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
}

/// A cut during COMMIT after the server got it: applied, and the client is told the outcome
/// is unknown (never a plain success, never "not applied").
#[tokio::test]
async fn cut_during_commit_after_forwarding_is_unknown_and_applied() {
    let Some(r) = rig("kp_commit2").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"COMMIT",
        forward: true,
    });
    let started = Instant::now();
    let err = insert_in_tx(&r.through, "kp_commit2").await.unwrap_err();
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
    assert_eq!(count(&r.direct, "kp_commit2").await, 1);
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit2")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// A cut during COMMIT before the server got it: not applied, same error.
#[tokio::test]
async fn cut_during_commit_before_forwarding_is_unknown_and_not_applied() {
    let Some(r) = rig("kp_commit3").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"COMMIT",
        forward: false,
    });
    let err = insert_in_tx(&r.through, "kp_commit3").await.unwrap_err();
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
    assert_eq!(count(&r.direct, "kp_commit3").await, 0);
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit3")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// A cut in the middle of a statement inside a transaction: typed, retryable, nothing applied.
#[tokio::test]
async fn cut_mid_statement_in_a_transaction_applies_nothing() {
    let Some(r) = rig("kp_commit4").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"INSERT",
        forward: false,
    });
    let err = insert_in_tx(&r.through, "kp_commit4").await.unwrap_err();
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
    assert_eq!(count(&r.direct, "kp_commit4").await, 0);
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit4")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// The connection is lost during `COMMIT`: nobody knows whether it was applied, so neither
/// `after_commit` nor `after_rollback` runs (Rails: the transaction is invalidated). A `COMMIT` that the
/// server refused is a rollback, and `after_rollback` runs.
#[tokio::test]
async fn an_unknown_commit_runs_neither_callback() {
    let Some(r) = rig("kp_commit6").await else {
        return;
    };
    let ran = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let commit = async |sql: &str| {
        let tx = r.through.begin().await.unwrap();
        for what in ["commit", "rollback"] {
            let ran = ran.clone();
            let f = move || ran.lock().unwrap().push(what);
            if what == "commit" {
                tx.after_commit(f);
            } else {
                tx.after_rollback(f);
            }
        }
        raw::execute(sql).run().on(&tx).await.unwrap();
        tx.commit().await
    };
    for forward in [true, false] {
        r.proxy.mode(Mode::CutOn {
            pattern: b"COMMIT",
            forward,
        });
        let err = commit("INSERT INTO kp_commit6 VALUES (1, 1)").await;
        assert!(err.unwrap_err().outcome_unknown());
        r.proxy.pass();
        r.through.finish_callbacks().await;
        assert!(ran.lock().unwrap().is_empty(), "forward: {forward}");
        if forward {
            // The client is cut off before the server is done with the COMMIT it got.
            let applied = async {
                while count(&r.direct, "kp_commit6").await == 0 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let applied = tokio::time::timeout(BOUND, applied).await;
            applied.expect("the forwarded COMMIT was not applied");
        }
        raw::execute("DELETE FROM kp_commit6")
            .run()
            .on(&r.direct)
            .await
            .unwrap();
    }
    raw::execute(
        "ALTER TABLE kp_commit6 ADD CONSTRAINT kp6_u UNIQUE (n) DEFERRABLE INITIALLY DEFERRED",
    )
    .run()
    .on(&r.direct)
    .await
    .unwrap();
    let err = commit("INSERT INTO kp_commit6 VALUES (7, 7), (8, 7)").await;
    assert!(!err.unwrap_err().outcome_unknown());
    assert_eq!(*ran.lock().unwrap(), ["rollback"]);
    raw::execute("DROP TABLE kp_commit6")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// An autocommit write cut after the server got it: applied, outcome unknown, not retryable.
#[tokio::test]
async fn cut_mid_autocommit_write_is_unknown() {
    let Some(r) = rig("kp_commit5").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"INSERT",
        forward: true,
    });
    let err = raw::execute("INSERT INTO kp_commit5 VALUES (1, 1)")
        .run()
        .on(&r.through)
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
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit5")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// A read cut mid result: typed, retryable, then the pool serves again.
#[tokio::test]
async fn cut_mid_read_is_typed_and_retryable() {
    let Some(r) = rig("kp_read").await else {
        return;
    };
    r.proxy.mode(Mode::CutOn {
        pattern: b"SELECT count",
        forward: true,
    });
    let err = raw::query::<(i64,)>("SELECT count(*) FROM kp_read")
        .one()
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::ConnectionLost { .. }) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_read")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// The server goes away and comes back: statements fail typed while it is down, and the pool
/// serves a fresh query within 5 s of it accepting again.
#[tokio::test]
async fn server_restart_recovers_within_five_seconds() {
    let Some(r) = rig("kp_commit7").await else {
        return;
    };
    assert_eq!(count(&r.through, "kp_commit7").await, 0);
    r.proxy.stop();
    let started = Instant::now();
    let err = raw::query::<(i64,)>("SELECT count(*) FROM kp_commit7")
        .one()
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(started.elapsed() < BOUND, "hung");
    assert!(
        matches!(
            err,
            Error::ConnectionLost { .. } | Error::PoolTimeout { .. }
        ),
        "{err:?}"
    );
    assert!(err.is_retryable());
    r.proxy.restart().await;
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit7")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// A slow network is not a failure: every statement succeeds with the right data.
#[tokio::test]
async fn delayed_network_succeeds() {
    let Some(r) = rig("kp_commit8").await else {
        return;
    };
    r.proxy.mode(Mode::Delay(Duration::from_millis(150)));
    insert_in_tx(&r.through, "kp_commit8").await.unwrap();
    assert_eq!(count(&r.through, "kp_commit8").await, 1);
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit8")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

const DEADLINE: Duration = Duration::from_secs(1);

/// Blackholed network, read: ends by the client deadline (not TCP), typed and retryable, the
/// connection is discarded so the one-connection pool serves again once the path is back.
#[tokio::test]
async fn blackhole_read_ends_by_the_client_deadline() {
    let Some(r) = rig_with("kp_commit9", Some(DEADLINE)).await else {
        return;
    };
    r.proxy.mode(Mode::Blackhole);
    let started = Instant::now();
    let err = raw::query::<(i64,)>("SELECT count(*) FROM kp_commit9")
        .one()
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 3, "{:?}", started.elapsed());
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::BeforeSend
            }
        ) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit9")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// Blackholed network, autocommit write: unknown outcome, not retryable.
#[tokio::test]
async fn blackhole_autocommit_write_is_unknown() {
    let Some(r) = rig_with("kp_commit10", Some(DEADLINE)).await else {
        return;
    };
    r.proxy.mode(Mode::Blackhole);
    let started = Instant::now();
    let err = raw::execute("INSERT INTO kp_commit10 VALUES (1, 1)")
        .run()
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 3);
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
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    raw::execute("DROP TABLE kp_commit10")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// Blackholed network inside a transaction: `InTransaction`, retryable, nothing applied, and
/// no session left idle in a transaction.
#[tokio::test]
async fn blackhole_in_a_transaction_applies_nothing() {
    let Some(r) = rig_with("kp_commit11", Some(DEADLINE)).await else {
        return;
    };
    let started = Instant::now();
    let err = r
        .through
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO kp_commit11 VALUES (1, 1)")
                .run()
                .on(tx)
                .await?;
            r.proxy.mode(Mode::Blackhole);
            raw::execute("INSERT INTO kp_commit11 VALUES (2, 2)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 4, "{:?}", started.elapsed());
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::InTransaction
            }
        ) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    assert_eq!(count(&r.direct, "kp_commit11").await, 0);
    raw::execute("DROP TABLE kp_commit11")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

/// With no client deadline nothing changes: the option is off by default and a slow answer
/// below it is not an error.
#[tokio::test]
async fn deadline_does_not_fire_below_its_value() {
    let Some(r) = rig_with("kp_commit12", Some(Duration::from_secs(3))).await else {
        return;
    };
    r.proxy.mode(Mode::Delay(Duration::from_millis(100)));
    insert_in_tx(&r.through, "kp_commit12").await.unwrap();
    r.proxy.pass();
    assert_eq!(count(&r.through, "kp_commit12").await, 1);
    raw::execute("DROP TABLE kp_commit12")
        .run()
        .on(&r.direct)
        .await
        .unwrap();
}

// -- the remaining blackhole rows ---------------------------------------------------

#[model(table_name = "kp_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub n: i64,
}

#[model(table_name = "kp_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub n: i64,
}

/// `rig` makes `id bigint` with no default; the model writes need a generated id.
/// The two shop tests share fixed table names (the models name them); one at a time.
static SHOP_TABLES: scratch::Serial = scratch::Serial::new("kpi15_proxy_SHOP_TABLES");

async fn serial_shops(db: &Db) {
    drop_tables(db, &["kp_items", "kp_shops"]).await;
    raw::execute("CREATE TABLE kp_shops (id bigserial PRIMARY KEY, n bigint NOT NULL)")
        .run()
        .on(db)
        .await
        .unwrap();
}

async fn drop_tables(db: &Db, tables: &[&str]) {
    for t in tables {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

/// A read that goes on after the first batch: the second batch hits the blackhole.
#[tokio::test]
async fn blackhole_streamed_read_ends_by_the_deadline() {
    let _own = SHOP_TABLES.lock().await;
    let Some(r) = rig_with("kp_shops", Some(DEADLINE)).await else {
        return;
    };
    serial_shops(&r.direct).await;
    for i in 1..=4 {
        Shop::new()
            .set(Shop::n, i)
            .create()
            .on(&r.direct)
            .await
            .unwrap();
    }
    let started = Instant::now();
    let err = Shop::query()
        .batch_size(2)
        .find_each(async |_| {
            r.proxy.mode(Mode::Blackhole);
            Ok(())
        })
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(
        started.elapsed() < DEADLINE * 4,
        "{:?} {err:?}",
        started.elapsed()
    );
    // Between two batches the pool's release ping meets the blackhole and drops the connection;
    // the reconnect is bounded by the same deadline, so it is `ConnectionLost` too.
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::BeforeSend
            }
        ) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    drop_tables(&r.direct, &["kp_shops"]).await;
}

#[tokio::test]
async fn blackhole_preload_ends_by_the_deadline() {
    let _own = SHOP_TABLES.lock().await;
    let Some(r) = rig_with("kp_shops", Some(DEADLINE)).await else {
        return;
    };
    serial_shops(&r.direct).await;
    raw::execute(
        "CREATE TABLE kp_items (id bigserial PRIMARY KEY, shop_id bigint NOT NULL REFERENCES kp_shops(id), n bigint NOT NULL)",
    )
    .run().on(&r.direct)
    .await
    .unwrap();
    let shop = Shop::new()
        .set(Shop::n, 1)
        .create()
        .on(&r.direct)
        .await
        .unwrap();
    Item::new()
        .set(Item::shop_id, shop.id)
        .set(Item::n, 1)
        .create()
        .on(&r.direct)
        .await
        .unwrap();
    r.proxy.mode(Mode::Blackhole);
    let started = Instant::now();
    let err = Shop::query()
        .includes(Shop::items)
        .preload_onto(vec![shop])
        .on(&r.through)
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 4, "{:?}", started.elapsed());
    assert!(
        matches!(err, Error::ConnectionLost { .. }) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    drop_tables(&r.direct, &["kp_items", "kp_shops"]).await;
}

#[tokio::test]
async fn blackhole_in_a_savepoint_applies_nothing() {
    let Some(r) = rig_with("kp_commit13", Some(DEADLINE)).await else {
        return;
    };
    let started = Instant::now();
    let err = r
        .through
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO kp_commit13 VALUES (1, 1)")
                .run()
                .on(tx)
                .await?;
            let _sp = tx.savepoint("sp").await?;
            raw::execute("INSERT INTO kp_commit13 VALUES (2, 2)")
                .run()
                .on(tx)
                .await?;
            r.proxy.mode(Mode::Blackhole);
            raw::execute("INSERT INTO kp_commit13 VALUES (3, 3)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 4, "{:?}", started.elapsed());
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::InTransaction
            }
        ) && err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    assert_eq!(count(&r.direct, "kp_commit13").await, 0);
    drop_tables(&r.direct, &["kp_commit13"]).await;
}

/// The network goes dark between two uses of a warm connection: the transaction's `BEGIN`
/// meets the blackhole, ends by the deadline, and the pool recovers.
#[tokio::test]
async fn blackhole_before_begin_ends_by_the_deadline() {
    let Some(r) = rig_with("kp_commit16", Some(DEADLINE)).await else {
        return;
    };
    let (proxy, via) = Proxy::start(&tagged(&crate::common::pg_url().unwrap(), &r.tag)).await;
    let through = Db::connect_with(
        ConnectOptions::new(&via)
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(2))
            .client_timeout(DEADLINE),
    )
    .await
    .unwrap();
    let r = Rig {
        proxy,
        through,
        direct: r.direct,
        tag: r.tag,
    };
    count(&r.through, "kp_commit16").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    r.proxy.mode(Mode::Blackhole);
    let started = Instant::now();
    let err = tokio::time::timeout(
        DEADLINE * 8,
        r.through.transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO kp_commit16 VALUES (1, 1)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        }),
    )
    .await
    .expect("the transaction hung past its deadline")
    .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 4, "{:?}", started.elapsed());
    assert!(matches!(err, Error::ConnectionLost { .. }), "{err:?}");
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    assert_eq!(count(&r.direct, "kp_commit16").await, 0);
    drop_tables(&r.direct, &["kp_commit16"]).await;
}

/// The COMMIT itself goes into the blackhole: the outcome is unknown, so it is not retryable.
#[tokio::test]
async fn blackhole_during_commit_is_unknown() {
    let Some(r) = rig_with("kp_commit14", Some(DEADLINE)).await else {
        return;
    };
    let started = Instant::now();
    let err = r
        .through
        .transaction::<_, _, Error>(async |tx| {
            raw::execute("INSERT INTO kp_commit14 VALUES (1, 1)")
                .run()
                .on(tx)
                .await?;
            r.proxy.mode(Mode::Blackhole);
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 4, "{:?}", started.elapsed());
    assert!(
        matches!(
            err,
            Error::ConnectionLost {
                phase: Phase::Commit
            }
        ) && err.outcome_unknown()
            && !err.is_retryable(),
        "{err:?}"
    );
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    drop_tables(&r.direct, &["kp_commit14"]).await;
}

struct KpMigration;

impl Change for KpMigration {
    fn change(&self, s: &mut Schema) {
        s.create_table("kp_migrated", |t| {
            t.id();
        });
    }
}

/// The migration runner meets a blackholed server: it ends by the deadline, nothing is
/// applied, and a later run on a healthy network applies it.
#[tokio::test]
async fn blackhole_migration_ends_by_the_deadline() {
    let Some(r) = rig_with("kp_commit15", Some(DEADLINE)).await else {
        return;
    };
    drop_tables(&r.direct, &["kp_migrated", "schema_migrations"]).await;
    let migrations =
        || Migrations::new().add(20_240_101_000_001, "create_kp_migrated", KpMigration);
    r.proxy.mode(Mode::Blackhole);
    let started = Instant::now();
    let err = Migrator::new(&r.through, migrations())
        .up()
        .await
        .unwrap_err();
    assert!(started.elapsed() < DEADLINE * 6, "{:?}", started.elapsed());
    assert!(matches!(err, Error::ConnectionLost { .. }), "{err:?}");
    r.proxy.pass();
    recovered(&r.through, &r.direct, &r.tag).await;
    let present: i64 = raw::query::<(i64,)>(
        "SELECT count(*) FROM information_schema.tables WHERE table_name = 'kp_migrated'",
    )
    .one()
    .on(&r.direct)
    .await
    .unwrap()
    .0;
    assert_eq!(present, 0);
    Migrator::new(&r.through, migrations()).up().await.unwrap();
    drop_tables(
        &r.direct,
        &["kp_migrated", "schema_migrations", "kp_commit15"],
    )
    .await;
}

/// The scoped check sees this test's own sessions: a transaction held open on the pool under
/// test (through the proxy) is counted, and once it ends the count is zero again.
#[tokio::test]
async fn idle_check_counts_this_tests_own_sessions() {
    let Some(r) = rig("kp_commit17").await else {
        return;
    };
    let tx = r.through.begin().await.unwrap();
    raw::execute("INSERT INTO kp_commit17 VALUES (1, 1)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    assert_eq!(idle_in_transaction(&r.direct, &r.tag).await, 1);
    tx.rollback().await.unwrap();
    recovered(&r.through, &r.direct, &r.tag).await;
    drop_tables(&r.direct, &["kp_commit17"]).await;
}
