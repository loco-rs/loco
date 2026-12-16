//! Pool parity (D1887): the checkout timeout carries Rails' `ConnectionTimeoutError` message,
//! `flush_idle` (Rails `disconnect!`) is done when it returns, `Connection::verify` is `verify!`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::ConnectOptions;

async fn pool(name: &str, max: u32, ms: u64) -> (Db, scratch::Scratch) {
    let path = scratch::path(format!("xd_pool_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let opts = ConnectOptions::new(format!("sqlite:{}?mode=rwc", path.display()))
        .max_connections(max)
        .acquire_timeout(Duration::from_millis(ms));
    let db = Db::connect_with(opts).await.unwrap();
    (db, path)
}

#[tokio::test]
async fn checkout_timeout_message_is_rails() {
    let (db, _guard) = pool("timeout", 1, 200).await;
    let _held = db.acquire().await.unwrap();
    let err = db.acquire().await.err().unwrap();
    assert!(matches!(err, Error::PoolTimeout { .. }), "{err:?}");
    let text = err.to_string();
    assert!(
        text.starts_with(
            "could not obtain a connection from the pool within 0.200 seconds (waited 0."
        ),
        "{text}"
    );
    assert!(
        text.ends_with("seconds); all pooled connections were in use"),
        "{text}"
    );
}

#[tokio::test]
async fn flush_idle_is_synchronous_and_verify_keeps_a_live_connection() {
    let (db, _guard) = pool("flush", 2, 1000).await;
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    drop((a, b));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(db.pool_status().size, 2);
    db.flush_idle(0).await;
    assert_eq!(db.pool_status().size, 0);
    let conn = db.acquire().await.unwrap();
    conn.verify().await.unwrap();
    assert_eq!(db.pool_status().size, 1);
}
