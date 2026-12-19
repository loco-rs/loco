//! SQLite shared-cache mode and `read_uncommitted` transactions (D970, Rails
//! `sqlite3/transaction_test`): the level is accepted only with shared cache, the pragma holds
//! for the transaction and goes back at commit and rollback.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Error, Isolation, TxOptions};

async fn pragma(on: &impl Executor) -> i64 {
    raw::query::<(i64,)>("PRAGMA read_uncommitted")
        .one()
        .on(on)
        .await
        .unwrap()
        .0
}

fn fresh() -> scratch::Scratch {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    scratch::path(format!("d970_{}_{n}", std::process::id()))
}

async fn open(shared: bool) -> scratch::Held<Db> {
    let dir = fresh();
    let _ = std::fs::remove_dir_all(&dir);
    let db = Db::connect_with(
        ConnectOptions::new(format!("sqlite://{}/t.sqlite3", dir.display()))
            .max_connections(1)
            .shared_cache(shared),
    )
    .await
    .unwrap();
    scratch::Held::new(db, [dir])
}

fn ru() -> TxOptions {
    TxOptions::new().isolation(Isolation::ReadUncommitted)
}

#[tokio::test]
async fn shared_cache_flag() {
    assert!(open(true).await.shared_cache());
    assert!(!open(false).await.shared_cache());
}

#[tokio::test]
async fn refused_without_shared_cache_or_for_other_levels() {
    let off = open(false).await;
    let e = off
        .transaction_with(ru(), async |_| Ok::<_, Error>(()))
        .await;
    assert!(matches!(e, Err(Error::TransactionIsolation(_))), "{e:?}");
    let on = open(true).await;
    let e = on
        .transaction_with(
            TxOptions::new().isolation(Isolation::Serializable),
            async |_| Ok::<_, Error>(()),
        )
        .await;
    assert!(matches!(e, Err(Error::TransactionIsolation(_))), "{e:?}");
}

#[tokio::test]
async fn read_uncommitted_holds_for_the_transaction_only() {
    let db = open(true).await;
    assert_eq!(pragma(&*db).await, 0);
    db.transaction_with(ru(), async |tx| {
        assert_eq!(pragma(tx).await, 1);
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(pragma(&*db).await, 0, "reset after commit");
    let rolled: Result<(), Error> = db
        .transaction_with(ru(), async |tx| {
            assert_eq!(pragma(tx).await, 1);
            Err(Error::Configuration("boom".into()))
        })
        .await;
    assert!(rolled.is_err());
    assert_eq!(pragma(&*db).await, 0, "reset after rollback");
}

#[tokio::test]
async fn previous_value_is_put_back() {
    let dir = fresh();
    let _ = std::fs::remove_dir_all(&dir);
    let db = Db::connect_with(
        ConnectOptions::new(format!("sqlite://{}/t.sqlite3", dir.display()))
            .max_connections(1)
            .shared_cache(true)
            .pragma("read_uncommitted", "1"),
    )
    .await
    .unwrap();
    assert_eq!(pragma(&db).await, 1);
    db.transaction_with(ru(), async |_| Ok::<_, Error>(()))
        .await
        .unwrap();
    assert_eq!(pragma(&db).await, 1);
}

#[tokio::test]
async fn postgres_refuses_shared_cache() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let e = Db::connect_with(ConnectOptions::new(url).shared_cache(true)).await;
    assert!(matches!(e, Err(Error::Unsupported { .. })), "{e:?}");
}

#[tokio::test]
async fn encoding_and_timeouts() {
    let db = open(false).await;
    let (enc,): (String,) = raw::query("PRAGMA encoding").one().on(&*db).await.unwrap();
    assert_eq!(enc, "UTF-8");
    // No busy timeout (Rails `timeout: nil`) and a typed one both connect; a bad value cannot be written.
    for timeout in [None, Some(std::time::Duration::from_millis(250))] {
        let dir = fresh();
        let db = Db::connect_with(
            ConnectOptions::new(format!("sqlite://{}/t.sqlite3", dir.display()))
                .lock_timeout(timeout),
        )
        .await
        .unwrap();
        let (one,): (i64,) = raw::query("SELECT 1").one().on(&db).await.unwrap();
        assert_eq!(one, 1);
    }
}
