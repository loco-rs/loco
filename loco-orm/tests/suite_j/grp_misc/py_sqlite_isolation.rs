//! SQLite `Isolation::ReadUncommitted` (unit PY, D666): Rails `sqlite3_adapter_test` /
//! `transaction_isolation_test`. Only `read_uncommitted` exists on SQLite, and only on a
//! shared-cache connection; the setting is reset when the transaction ends.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error, Isolation, TxOptions};

async fn db(name: &str, shared: bool, conns: u32) -> (Db, scratch::Scratch) {
    let d = scratch::path(format!("py_iso_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let url = format!("sqlite://{}", d.join("db.sqlite3").display());
    let db = Db::connect_with(
        ConnectOptions::new(url)
            .shared_cache(shared)
            .max_connections(conns),
    )
    .await
    .unwrap();
    raw::execute("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    (db, d)
}

async fn read_uncommitted(db: &impl loco_orm::Executor) -> i64 {
    raw::query::<(i64,)>("PRAGMA read_uncommitted")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn needs_a_shared_cache() {
    let (db, _guard) = db("nocache", false, 2).await;
    let r: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::ReadUncommitted),
            async |_tx| Ok(()),
        )
        .await;
    let e = r.unwrap_err();
    assert!(
        matches!(e, Error::TransactionIsolation(m) if m.contains("shared-cache mode")),
        "{e:?}"
    );
}

#[tokio::test]
async fn other_levels_are_refused() {
    let (db, _guard) = db("levels", true, 2).await;
    for level in [
        Isolation::ReadCommitted,
        Isolation::RepeatableRead,
        Isolation::Serializable,
    ] {
        let r: Result<(), Error> = db
            .transaction_with(TxOptions::new().isolation(level), async |_tx| Ok(()))
            .await;
        let e = r.unwrap_err();
        assert!(
            matches!(e, Error::TransactionIsolation(m) if m.contains("read_uncommitted")),
            "{level:?}"
        );
    }
}

#[tokio::test]
async fn reads_another_transactions_uncommitted_row_and_resets() {
    let (db, _guard) = db("read", true, 2).await;
    let outer: Result<(), Error> = db
        .transaction(async |tx| {
            raw::execute("INSERT INTO notes (body) VALUES ('draft')")
                .run()
                .on(tx)
                .await?;
            // A second connection with read_uncommitted sees the open transaction's row. It is
            // another task's: a `db.transaction` in this one would join the open block.
            let other = db.clone();
            let seen: Result<(i64, i64), Error> = tokio::spawn(async move {
                other
                    .transaction_with(
                        TxOptions::new()
                            .isolation(Isolation::ReadUncommitted)
                            .deferred(),
                        async |inner| {
                            let n = raw::query::<(i64,)>("SELECT COUNT(*) FROM notes")
                                .one()
                                .on(inner)
                                .await?
                                .0;
                            Ok((n, read_uncommitted(inner).await))
                        },
                    )
                    .await
            })
            .await
            .unwrap();
            assert_eq!(seen?, (1, 1));
            Ok(())
        })
        .await;
    outer.unwrap();
    // The connection setting does not leak to later transactions.
    for _ in 0..4 {
        assert_eq!(read_uncommitted(&db).await, 0);
    }
}

#[tokio::test]
async fn a_rollback_resets_it_too() {
    let (db, _guard) = db("rollback", true, 1).await;
    let r: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::ReadUncommitted),
            async |tx| {
                assert_eq!(read_uncommitted(tx).await, 1);
                Err(Error::Configuration("boom".to_owned()))
            },
        )
        .await;
    assert!(r.is_err());
    assert_eq!(read_uncommitted(&db).await, 0);
}
