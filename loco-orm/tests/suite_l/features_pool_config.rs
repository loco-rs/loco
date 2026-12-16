//! Feature `pool_config` (KPI 7): `ConnectOptions` sizes the pool. With a pool of two
//! connections and a short acquire timeout, the third borrower is refused instead of
//! waiting forever, and gets in once a connection comes back. Guide: `basics.md` §11.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};
use std::time::{Duration, Instant};

async fn every_check(url: &str) -> Result<()> {
    let options = ConnectOptions::new(url)
        .max_connections(2)
        .min_connections(0)
        .acquire_timeout(Duration::from_millis(300));
    let db = Db::connect_with(options).await?;
    raw::execute("CREATE TABLE IF NOT EXISTS fpc_t (n INTEGER)")
        .run(&db)
        .await?;

    let first = db.acquire().await?;
    let second = db.acquire().await?;
    assert!(db.pool_status().size <= 2, "{:?}", db.pool_status());

    // Both connections are checked out: the next acquire waits, then fails.
    let started = Instant::now();
    let refused = db.acquire().await;
    assert!(
        matches!(refused, Err(Error::PoolTimeout { .. })),
        "a third connection came out of a pool of two"
    );
    assert!(
        started.elapsed() >= Duration::from_millis(250),
        "{:?}",
        started.elapsed()
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );

    // Returning one connection lets the next borrower in.
    drop(first);
    let third = db.acquire().await?;
    assert!(db.pool_status().size <= 2);
    drop((second, third));
    raw::execute("DROP TABLE fpc_t").run(&db).await?;
    db.close().await;
    Ok(())
}

#[tokio::test]
async fn max_connections_and_acquire_timeout_bound_the_pool() -> Result<()> {
    let path = scratch::path(format!("loco-orm-fpc-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let result = every_check(&format!("sqlite://{}", path.display())).await;
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    result?;
    if let Ok(url) = std::env::var("ORM_PG_URL") {
        every_check(&url).await?;
    }
    Ok(())
}
