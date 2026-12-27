//! Real-app stress on PostgreSQL: statement counts (N+1), `EXPLAIN` of the hot
//! lookups, and transfers/counters under concurrent tasks on the pool. The workers are
//! `JoinSet` tasks in the test only; the library calls are the pool APIs.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::scratch;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Retry, TxOptions};

#[model(table_name = "st_sx_wallets")]
pub struct Wallet {
    pub id: i64,
    pub balance: i64,
}

#[model(table_name = "st_sx_tags")]
pub struct Tag {
    pub id: i64,
    pub slug: String,
}

#[model(table_name = "st_sx_docs")]
pub struct Doc {
    pub id: i64,
    pub hits: i32,
    #[lock_version]
    pub lock_version: i32,
}

#[model(table_name = "st_sx_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: i64,
    pub name: String,
}

#[model(table_name = "st_sx_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: i64,
    pub shop_id: i64,
    pub name: String,
}

/// The tests share table names: one at a time.
static SERIAL: scratch::Serial = scratch::Serial::new("st_stress_pg_SERIAL");

async fn setup(url: &str) -> (scratch::SerialGuard, Db) {
    let guard = SERIAL.lock().await;
    let db = Db::connect_with(ConnectOptions::new(url).max_connections(8))
        .await
        .unwrap();
    for sql in [
        "DROP TABLE IF EXISTS st_sx_items",
        "DROP TABLE IF EXISTS st_sx_shops",
        "DROP TABLE IF EXISTS st_sx_wallets",
        "DROP TABLE IF EXISTS st_sx_tags",
        "DROP TABLE IF EXISTS st_sx_docs",
        "CREATE TABLE st_sx_tags (id bigserial PRIMARY KEY, slug text NOT NULL UNIQUE)",
        "CREATE TABLE st_sx_docs (id bigint PRIMARY KEY, hits integer NOT NULL DEFAULT 0, lock_version integer NOT NULL DEFAULT 0)",
        "CREATE TABLE st_sx_wallets (id bigint PRIMARY KEY, balance bigint NOT NULL)",
        "CREATE TABLE st_sx_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
        "CREATE TABLE st_sx_items (id bigserial PRIMARY KEY, shop_id bigint NOT NULL REFERENCES st_sx_shops(id), name text NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    (guard, db)
}

fn pg_url() -> Option<String> {
    let url = crate::common::pg_url().ok();
    if url.is_none() {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
    }
    url
}

#[tokio::test]
async fn preload_is_not_n_plus_one() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    for i in 0..30 {
        let shop = Shop::new()
            .set(Shop::name, format!("s{i}"))
            .create()
            .on(&db)
            .await
            .unwrap();
        for j in 0..3 {
            Item::new()
                .set(Item::shop_id, shop.id)
                .set(Item::name, format!("i{j}"))
                .create()
                .on(&db)
                .await
                .unwrap();
        }
    }
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    db.on_statement(move |e| {
        if e.sql()
            .trim_start()
            .to_ascii_uppercase()
            .starts_with("SELECT")
        {
            c.fetch_add(1, Ordering::Relaxed);
        }
    });
    let shops = Shop::query()
        .eager_load(Shop::items)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(shops.len(), 30);
    assert!(shops.iter().all(|s| s.items().len() == 3));
    assert!(
        count.load(Ordering::Relaxed) <= 2,
        "eager load is one statement, got {}",
        count.load(Ordering::Relaxed)
    );
}

/// Concurrent transfers in opposite directions between two wallets: row locks taken in
/// opposite orders deadlock, `Retry` re-runs the block, and the total never changes.
#[tokio::test]
async fn transfers_conserve_total_under_deadlocks() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    for id in 1..=8 {
        Wallet::new()
            .set(Wallet::id, id)
            .set(Wallet::balance, 1000)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let runs: Arc<[AtomicUsize]> = (0..24).map(|_| AtomicUsize::new(0)).collect();
    let meet: Arc<[tokio::sync::Barrier]> = (0..4).map(|_| tokio::sync::Barrier::new(2)).collect();
    let jobs = (0..24_i64).map(|n| {
        let db = db.clone();
        let (runs, meet) = (Arc::clone(&runs), Arc::clone(&meet));
        async move {
            // Six transfers for each pair of wallets, three each way. When one is the victim of a
            // deadlock, another of its pair gets through, so it loses to five others at most.
            let pair = n % 4 * 2;
            let (from, to) = if n / 4 % 2 == 0 { (1, 2) } else { (2, 1) };
            let (from, to) = (from + pair, to + pair);
            let run = &runs[usize::try_from(n).unwrap()];
            // The first two of each pair hold a lock each before they ask for the other's.
            let meet = (n < 8).then(|| &meet[usize::try_from(n % 4).unwrap()]);
            db.transaction_with(
                TxOptions::new().retry(Retry::times(10)),
                async |tx| -> Result<()> {
                    let first = run.fetch_add(1, Ordering::Relaxed) == 0;
                    let a = Wallet::query().lock().find(from).on(tx).await?;
                    if let Some(meet) = meet.filter(|_| first) {
                        let limit = std::time::Duration::from_millis(500);
                        let _ = tokio::time::timeout(limit, meet.wait()).await;
                    }
                    let b = Wallet::query().lock().find(to).on(tx).await?;
                    let (ab, bb) = (a.balance, b.balance);
                    a.change()
                        .set(Wallet::balance, ab - 10)
                        .update()
                        .on(tx)
                        .await?;
                    b.change()
                        .set(Wallet::balance, bb + 10)
                        .update()
                        .on(tx)
                        .await?;
                    Ok(())
                },
            )
            .await
        }
    });
    let results = futures::future::join_all(jobs).await;
    let runs: Vec<_> = runs.iter().map(|n| n.load(Ordering::Relaxed)).collect();
    eprintln!("runs of each transfer: {runs:?}");
    for r in results {
        r.unwrap();
    }
    assert!(runs.iter().any(|n| *n > 1), "no deadlock: {runs:?}");
    let total: i64 = Wallet::query()
        .all()
        .on(&db)
        .await
        .unwrap()
        .iter()
        .map(|w| w.balance)
        .sum();
    assert_eq!(total, 8000);
}

/// 32 tasks add to one counter with `with_lock`: no lost update.
#[tokio::test]
async fn with_lock_counter_loses_nothing() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    let w = Wallet::new()
        .set(Wallet::id, 1)
        .set(Wallet::balance, 0)
        .create()
        .on(&db)
        .await
        .unwrap();
    let jobs = (0..32).map(|_| {
        let (db, w) = (db.clone(), w.clone());
        async move {
            db.with_lock(
                &w,
                TxOptions::new(),
                async |tx, locked: Wallet| -> Result<()> {
                    let next = locked.balance + 1;
                    locked
                        .change()
                        .set(Wallet::balance, next)
                        .update()
                        .on(tx)
                        .await?;
                    Ok(())
                },
            )
            .await
        }
    });
    for r in futures::future::join_all(jobs).await {
        r.unwrap();
    }
    assert_eq!(Wallet::find(1).on(&db).await.unwrap().balance, 32);
}

/// The FK column has no index in this hand-written schema: `EXPLAIN` shows it, and the plan
/// text is available from the typed query.
#[tokio::test]
async fn explain_surfaces_missing_fk_index() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    raw::execute("INSERT INTO st_sx_shops (name) SELECT 's' || g FROM generate_series(1, 2000) g")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO st_sx_items (shop_id, name) SELECT 1 + (g % 2000), 'i' FROM generate_series(1, 20000) g")
        .run().on(&db).await.unwrap();
    raw::execute("ANALYZE").run().on(&db).await.unwrap();
    let plan = Item::filter(Item::shop_id.eq(7))
        .explain()
        .on(&db)
        .await
        .unwrap();
    assert!(plan.contains("Seq Scan"), "{plan}");
    raw::execute("CREATE INDEX ON st_sx_items (shop_id)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("ANALYZE").run().on(&db).await.unwrap();
    let plan = Item::filter(Item::shop_id.eq(7))
        .explain()
        .on(&db)
        .await
        .unwrap();
    assert!(plan.contains("Index") || plan.contains("Bitmap"), "{plan}");
}

/// 24 racers on one unique slug: one row, one creator, everyone gets the row back.
#[tokio::test]
async fn create_or_find_by_is_idempotent_under_race() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    let jobs = (0..24).map(|_| {
        let db = db.clone();
        async move {
            Tag::query()
                .create_or_find_by(Tag::slug.eq("rust"), Tag::new().set(Tag::slug, "rust"))
                .on(&db)
                .await
        }
    });
    let results: Vec<_> = futures::future::join_all(jobs).await;
    let made = results.iter().filter(|r| r.as_ref().unwrap().1).count();
    assert_eq!(made, 1);
    assert_eq!(Tag::query().count().on(&db).await.unwrap(), 1);
}

/// `update_counters` is one `col = col + n` statement: 24 tasks lose nothing.
#[tokio::test]
async fn update_counters_loses_nothing() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    Doc::new()
        .set(Doc::id, 1)
        .set(Doc::hits, 0)
        .create()
        .on(&db)
        .await
        .unwrap();
    let jobs = (0..24).map(|_| {
        let db = db.clone();
        async move {
            Doc::counters([1_i64])
                .add(Doc::hits, 1)
                .update()
                .on(&db)
                .await
        }
    });
    for r in futures::future::join_all(jobs).await {
        r.unwrap();
    }
    assert_eq!(Doc::find(1).on(&db).await.unwrap().hits, 24);
}

/// Racing writers on one `#[lock_version]` row: every write either lands or is `stale`;
/// the number that landed equals the version.
#[tokio::test]
async fn lock_version_writers_are_stale_or_land() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    let doc = Doc::new()
        .set(Doc::id, 1)
        .set(Doc::hits, 0)
        .create()
        .on(&db)
        .await
        .unwrap();
    let jobs = (0..12).map(|_| {
        let (db, doc) = (db.clone(), doc.clone());
        async move { doc.change().set(Doc::hits, 7).update().on(&db).await }
    });
    let results = futures::future::join_all(jobs).await;
    let won = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(won, 1, "all started from version 0");
    assert!(results
        .iter()
        .filter_map(|r| r.as_ref().err())
        .all(|e| e.label() == "stale"));
    assert_eq!(Doc::find(1).on(&db).await.unwrap().lock_version, 1);
}

/// A transaction whose future is dropped (timeout, client gone) releases its row lock.
#[tokio::test]
async fn dropped_transaction_releases_locks() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    Wallet::new()
        .set(Wallet::id, 1)
        .set(Wallet::balance, 5)
        .create()
        .on(&db)
        .await
        .unwrap();
    let held = tokio::time::timeout(std::time::Duration::from_millis(200), async {
        db.transaction(async |tx| -> Result<()> {
            Wallet::query().lock().find(1).on(tx).await?;
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            Ok(())
        })
        .await
    })
    .await;
    assert!(held.is_err(), "the block was cut off");
    let next = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        db.transaction(async |tx| -> Result<i64> {
            Ok(Wallet::query().lock().find(1).on(tx).await?.balance)
        }),
    )
    .await;
    assert_eq!(next.expect("the lock was released").unwrap(), 5);
}

/// A pool of two connections and 12 transactions: they queue, none deadlocks the pool.
#[tokio::test]
async fn small_pool_queues_transactions() {
    let Some(url) = pg_url() else { return };
    let (_guard, _big) = setup(&url).await;
    let db = Db::connect_with(ConnectOptions::new(&url).max_connections(2))
        .await
        .unwrap();
    let jobs = (0..12_i64).map(|n| {
        let db = db.clone();
        async move {
            db.transaction(async |tx| -> Result<()> {
                Wallet::new()
                    .set(Wallet::id, 100 + n)
                    .set(Wallet::balance, n)
                    .create()
                    .on(tx)
                    .await?;
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                Ok(())
            })
            .await
        }
    });
    for r in futures::future::join_all(jobs).await {
        r.unwrap();
    }
    assert_eq!(Wallet::query().count().on(&db).await.unwrap(), 12);
}

/// Write skew: each of two tasks reads the other's wallet and zeroes its own when the sum is
/// at least 100. Under `SERIALIZABLE` one of them must be retried and see the new sum, so
/// the final sum never drops below 0 of both: at most one wallet is zeroed per pair.
#[tokio::test]
async fn serializable_prevents_write_skew() {
    let Some(url) = pg_url() else { return };
    let (_guard, db) = setup(&url).await;
    Wallet::new()
        .set(Wallet::id, 1)
        .set(Wallet::balance, 60)
        .create()
        .on(&db)
        .await
        .unwrap();
    Wallet::new()
        .set(Wallet::id, 2)
        .set(Wallet::balance, 60)
        .create()
        .on(&db)
        .await
        .unwrap();
    let jobs = [1_i64, 2].map(|mine| {
        let db = db.clone();
        async move {
            db.transaction_with(
                TxOptions::new()
                    .isolation(loco_orm::Isolation::Serializable)
                    .retry(Retry::times(5)),
                async |tx| -> Result<()> {
                    let all: i64 = Wallet::query()
                        .all()
                        .on(tx)
                        .await?
                        .iter()
                        .map(|w| w.balance)
                        .sum();
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    if all >= 100 {
                        Wallet::filter(Wallet::id.eq(mine))
                            .change()
                            .set(Wallet::balance, 0)
                            .update_all()
                            .on(tx)
                            .await?;
                    }
                    Ok(())
                },
            )
            .await
        }
    });
    for r in futures::future::join_all(jobs).await {
        r.unwrap();
    }
    let total: i64 = Wallet::query()
        .all()
        .on(&db)
        .await
        .unwrap()
        .iter()
        .map(|w| w.balance)
        .sum();
    assert!(total >= 60, "write skew: both zeroed, total {total}");
}

/// A statement the server cancels (timeout) or a future cut off mid-statement leaves the
/// pooled connection clean: later statements on every connection succeed and no
/// transaction is left open.
#[tokio::test]
async fn cancelled_work_leaves_pool_clean() {
    let Some(url) = pg_url() else { return };
    let (_guard, _big) = setup(&url).await;
    let db = Db::connect_with(ConnectOptions::new(&url).max_connections(3))
        .await
        .unwrap();
    let timed = db
        .transaction_with(
            TxOptions::new().statement_timeout(std::time::Duration::from_millis(100)),
            async |tx| -> Result<()> {
                raw::query::<(i64,)>("SELECT 1 FROM pg_sleep(2)")
                    .one()
                    .on(tx)
                    .await?;
                Ok(())
            },
        )
        .await;
    assert_eq!(timed.unwrap_err().label(), "statement_timeout");
    let cut_pid = std::sync::atomic::AtomicI32::new(0);
    let cut = tokio::time::timeout(std::time::Duration::from_millis(500), async {
        db.transaction(async |tx| -> Result<()> {
            let (pid,) = raw::query::<(i32,)>("SELECT pg_backend_pid()")
                .one()
                .on(tx)
                .await?;
            cut_pid.store(pid, std::sync::atomic::Ordering::Relaxed);
            raw::query::<(i64,)>("SELECT 1 FROM pg_sleep(20)")
                .one()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
    })
    .await;
    assert!(cut.is_err());
    let cut_pid = cut_pid.into_inner();
    assert_ne!(cut_pid, 0, "cut off before its statement ran");
    // every connection of the pool answers, with the pool's default timeout, and none of them is
    // the one whose statement was cut off
    let probes = (0..9).map(|_| {
        let db = db.clone();
        async move {
            raw::query::<(i32, String)>(
                "SELECT pg_backend_pid(), current_setting('statement_timeout')",
            )
            .one()
            .on(&db)
            .await
        }
    });
    for r in futures::future::join_all(probes).await {
        let (pid, timeout) = r.unwrap();
        assert_eq!(
            timeout, "30s",
            "a per-transaction timeout leaked to the pool (30 s is the pool default)"
        );
        assert_ne!(
            pid, cut_pid,
            "a connection left inside a transaction was handed out"
        );
    }
    // The cut-off connection is closed in the background: the server shows it inside its aborted
    // transaction between the cancel and the close. No other connection may be in one at all.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let open: Vec<i32> = raw::query::<(i32,)>(
            "SELECT pid FROM pg_stat_activity WHERE datname = current_database() \
             AND (state LIKE 'idle in transaction%' OR query LIKE '%pg_sleep(20)%') \
             AND pid <> pg_backend_pid()",
        )
        .all()
        .on(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|(pid,)| pid)
        .collect();
        if open.is_empty() {
            break;
        }
        assert_eq!(open, [cut_pid], "a dropped transaction stayed open");
        assert!(
            std::time::Instant::now() < until,
            "the cut-off connection was never closed"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// A transaction whose `ROLLBACK` the server refuses is still open on its connection: nobody gets that connection again.
#[tokio::test]
async fn a_refused_rollback_closes_its_connection() {
    let Some(url) = pg_url() else { return };
    let (proxy, through) = crate::faultproxy::Proxy::start(&url).await;
    let db = Db::connect_with(ConnectOptions::new(&through).max_connections(1))
        .await
        .unwrap();
    let pid = async |on: &loco_orm::Transaction| {
        raw::query::<(i32,)>("SELECT pg_backend_pid()")
            .one()
            .on(on)
            .await
            .unwrap()
            .0
    };
    let tx = db.begin().await.unwrap();
    let left = pid(&tx).await;
    proxy.mode(crate::faultproxy::Mode::Garble {
        pattern: b"ROLLBACK",
        with: b"ROLLBACX",
    });
    drop(tx);
    // The pool has one place, so this waits for the end of the rollback.
    let tx = db.begin().await.unwrap();
    assert_ne!(pid(&tx).await, left);
}
