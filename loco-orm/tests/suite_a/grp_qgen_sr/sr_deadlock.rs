//! Legacy L43, `stock_transfer_race` (unit SR, D789): two transfers move one unit between the same two
//! stock rows in opposite directions. Each updates its source row, waits for the other to hold
//! its own, then updates its destination, so PostgreSQL finds a real deadlock and aborts one with
//! `Error::Deadlock`. `TxOptions::retry` re-runs the victim and both transfers land. SQLite has
//! no row locks (writers queue on the database lock), so there is no deadlock to take: the SQLite
//! test is a dialect skip. Postgres runs when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` is `guide_stock_transfer`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, Retry};
use tokio::sync::Barrier;

#[model(table_name = "srdl_stock")]
pub struct Stock {
    #[primary_key]
    pub id: i32,
    pub qty: i64,
}

/// `Stock.transaction { from.lock!; from.update!(qty: -1); to.update!(qty: +1) }` retried on a
/// deadlock victim (Rails: `rescue ActiveRecord::Deadlocked; retry`).
async fn guide_stock_transfer(
    db: &Db,
    from: i32,
    to: i32,
    hold: Arc<Barrier>,
    attempts: Arc<AtomicU32>,
) -> Result<()> {
    let retry = Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(20));
    db.transaction_with(TxOptions::new().retry(retry), async |tx| {
        let attempt = attempts.fetch_add(1, Ordering::SeqCst);
        Stock::filter(Stock::id.eq(from))
            .change()
            .set(Stock::qty, Stock::qty - 1)
            .update_all()
            .on(tx)
            .await?;
        if attempt < 2 {
            // Only the first round is choreographed: both now hold their source row.
            tokio::time::timeout(Duration::from_secs(5), hold.wait())
                .await
                .ok();
        }
        Stock::filter(Stock::id.eq(to))
            .change()
            .set(Stock::qty, Stock::qty + 1)
            .update_all()
            .on(tx)
            .await?;
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    // Dialect skip: SQLite takes one database-wide write lock, so opposite-order transfers queue
    // instead of deadlocking. The transfers themselves still balance.
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE srdl_stock (id INTEGER PRIMARY KEY, qty INTEGER NOT NULL)")
        .run()
        .on(&db)
        .await?;
    raw::execute("INSERT INTO srdl_stock (id, qty) VALUES (1, 5), (2, 5)")
        .run()
        .on(&db)
        .await?;
    let hold = Arc::new(Barrier::new(1));
    let attempts = Arc::new(AtomicU32::new(10));
    guide_stock_transfer(&db, 1, 2, hold.clone(), attempts.clone()).await?;
    guide_stock_transfer(&db, 2, 1, hold, attempts).await?;
    assert_eq!(Stock::find(1).on(&db).await?.qty, 5);
    assert_eq!(Stock::find(2).on(&db).await?.qty, 5);
    eprintln!("sr_deadlock: SQLite has no row locks; the deadlock run is a Postgres test");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sr_deadlock: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(4)).await?;
    raw::execute("DROP TABLE IF EXISTS srdl_stock")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE srdl_stock (id integer PRIMARY KEY, qty bigint NOT NULL)")
        .run()
        .on(&db)
        .await?;
    raw::execute("INSERT INTO srdl_stock (id, qty) VALUES (1, 5), (2, 5)")
        .run()
        .on(&db)
        .await?;

    let hold = Arc::new(Barrier::new(2));
    let attempts = Arc::new(AtomicU32::new(0));
    let (a, b) = tokio::join!(
        guide_stock_transfer(&db, 1, 2, hold.clone(), attempts.clone()),
        guide_stock_transfer(&db, 2, 1, hold, attempts.clone()),
    );
    a?;
    b?;
    // Two transfers committed, so there were at least three attempts: one was the deadlock victim.
    assert!(attempts.load(Ordering::SeqCst) >= 3, "no deadlock happened");
    // One unit each way: the totals and the rows are where they started.
    assert_eq!(Stock::find(1).on(&db).await?.qty, 5);
    assert_eq!(Stock::find(2).on(&db).await?.qty, 5);
    raw::execute("DROP TABLE srdl_stock").run().on(&db).await?;
    Ok(())
}
