//! `with_raw_connection` (a lost connection is retried within `Retry`'s budget), `advisory_locks_enabled` and the invalidation of
//! a PostgreSQL transaction by a rollback error (D2213). SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use loco_orm::error::Phase;
use loco_orm::{ConnectOptions, Db, Error, Retry};

fn lost() -> Error {
    Error::ConnectionLost {
        phase: Phase::BeforeSend,
    }
}

async fn flaky(db: &Db, retry: Option<Retry>, pause: Duration) -> (loco_orm::Result<()>, u32) {
    let attempts = AtomicU32::new(0);
    let r = db
        .with_raw_connection(retry, || async {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                tokio::time::sleep(pause).await;
                return Err(lost());
            }
            Ok(())
        })
        .await;
    (r, attempts.load(Ordering::SeqCst))
}

#[tokio::test]
async fn a_lost_connection_is_retried_only_when_allowed_and_in_time() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let (r, n) = flaky(&db, Some(Retry::times(1)), Duration::ZERO).await;
    assert!(r.is_ok() && n == 2);
    let (r, n) = flaky(&db, None, Duration::ZERO).await;
    assert!(matches!(r, Err(Error::ConnectionLost { .. })) && n == 1);
    let budget = Retry::times(1).deadline(Duration::from_millis(50));
    let (r, n) = flaky(&db, Some(budget), Duration::from_millis(100)).await;
    assert!(matches!(r, Err(Error::ConnectionLost { .. })) && n == 1);
    // Another error is never retried.
    let other = db
        .with_raw_connection(Some(Retry::times(3)), || async {
            Err::<(), _>(Error::Deadlock)
        })
        .await;
    assert!(matches!(other, Err(Error::Deadlock)));
}

#[tokio::test]
async fn advisory_locks_follow_the_option_on_postgres() {
    let lite = Db::connect("sqlite::memory:").await.unwrap();
    assert!(!lite.advisory_locks_enabled());
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let on = Db::connect(&url).await.unwrap();
    assert!(on.advisory_locks_enabled());
    let off = Db::connect_with(ConnectOptions::new(url).advisory_locks(false))
        .await
        .unwrap();
    assert!(!off.advisory_locks_enabled());
}

#[tokio::test]
async fn a_rollback_error_invalidates_a_postgres_transaction() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    let tx = db.begin().await.unwrap();
    assert!(!tx.is_invalidated());
    let r = tx
        .with_raw_connection(|| async { Err::<(), _>(Error::Deadlock) })
        .await;
    assert!(matches!(r, Err(Error::Deadlock)));
    assert!(tx.is_invalidated());
    tx.rollback().await.unwrap();
}
