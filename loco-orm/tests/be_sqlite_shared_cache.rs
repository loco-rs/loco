//! SQLite shared-cache mode and `read_uncommitted` (unit BE, D1032): Rails
//! `sqlite3/transaction_test.rb`. `Isolation::ReadUncommitted` needs shared-cache mode; the
//! pragma holds for the transaction and goes back when it ends.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Error, Isolation, TxOptions};

fn url(name: &str) -> (std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("be_shared_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let url = format!("sqlite://{}", dir.join("s.sqlite3").display());
    (dir, url)
}

async fn pragma(exec: &impl Executor) -> i64 {
    let (n,): (i64,) = raw::query("PRAGMA read_uncommitted")
        .one(exec)
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn read_uncommitted_needs_shared_cache() {
    let (dir, url) = url("plain");
    let db = Db::connect(&url).await.unwrap();
    assert!(!db.shared_cache());
    let err = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::ReadUncommitted),
            async |_tx| Ok::<_, Error>(()),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, Error::TransactionIsolation(_)), "{err}");
    assert!(
        err.to_string()
            .contains("You need to enable the shared-cache mode"),
        "{err}"
    );
    // every other level stays refused, shared cache or not
    for level in [
        Isolation::ReadCommitted,
        Isolation::RepeatableRead,
        Isolation::Serializable,
    ] {
        let err = db
            .transaction_with(TxOptions::new().isolation(level), async |_tx| {
                Ok::<_, Error>(())
            })
            .await
            .unwrap_err();
        assert!(matches!(err, Error::TransactionIsolation(_)));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn read_uncommitted_with_shared_cache_is_scoped_to_the_transaction() {
    let (dir, url) = url("shared");
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(1)
            .shared_cache(true),
    )
    .await
    .unwrap();
    assert!(db.shared_cache());
    assert_eq!(pragma(&db).await, 0);
    let inside = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::ReadUncommitted),
            async |tx| Ok::<_, Error>(pragma(tx).await),
        )
        .await
        .unwrap();
    assert_eq!(inside, 1);
    assert_eq!(pragma(&db).await, 0, "restored after commit");
    let rolled: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::ReadUncommitted),
            async |tx| {
                assert_eq!(pragma(tx).await, 1);
                Err(Error::Configuration("abort".into()))
            },
        )
        .await;
    assert!(rolled.is_err());
    assert_eq!(pragma(&db).await, 0, "restored after rollback");
    // another level is still refused in shared-cache mode
    let err = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::Serializable),
            async |_tx| Ok::<_, Error>(()),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, Error::TransactionIsolation(_)));
    let _ = std::fs::remove_dir_all(&dir);
}
