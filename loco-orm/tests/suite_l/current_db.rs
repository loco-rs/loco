//! The executor statements run on when none is named (D3822): the enclosing `Db::scope`, the
//! transaction of the enclosing block. Every test here runs inside a scope and never reads the
//! process default; that one is tested in its own process (`tests/default_db.rs`).
#![allow(clippy::unwrap_used)]

use crate::{common, scratch};
use loco_orm::{raw, Current, Db, Error, Executor};

async fn count(table: &str) -> loco_orm::Result<i64> {
    let (n,): (i64,) = raw::query(&format!("SELECT count(*) FROM {table}"))
        .one()
        .on(&Current::get()?)
        .await?;
    Ok(n)
}

#[tokio::test]
async fn scope_then_transaction() {
    let db = common::sqlite().await;
    raw::execute("CREATE TABLE cur_t (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();

    db.scope(async {
        assert_eq!(count("cur_t").await.unwrap(), 0);
        assert!(Current::db().is_some());
        // A transaction block scopes itself: a statement on `Current` joins it and rolls back with it.
        let out: Result<(), Error> = db
            .transaction(async |tx| {
                raw::execute("INSERT INTO cur_t VALUES (1)")
                    .run()
                    .on(&Current::get()?)
                    .await?;
                assert!(Current::get()?.transaction_uuid().is_some());
                // `Current::db` is the pool the transaction came from, not the transaction.
                assert!(Current::db().unwrap().transaction_uuid().is_none());
                let (n,): (i64,) = raw::query("SELECT count(*) FROM cur_t")
                    .one()
                    .on(tx)
                    .await?;
                assert_eq!(n, 1);
                Err(Error::RolledBack)
            })
            .await;
        assert!(matches!(out, Err(Error::RolledBack)));
        assert_eq!(count("cur_t").await.unwrap(), 0);
        assert!(Current::get().unwrap().transaction_uuid().is_none());
    })
    .await;
}

#[tokio::test]
async fn a_current_kept_past_its_block_fails_the_commit() {
    let db = common::sqlite().await;
    let mut kept = None;
    let out: Result<(), Error> = db
        .transaction(async |_tx| {
            kept = Some(Current::get()?);
            Ok(())
        })
        .await;
    assert!(matches!(out, Err(Error::Configuration(_))), "{out:?}");
    drop(kept);
}

#[tokio::test]
async fn free_transaction_and_now_use_the_scope() {
    let db = common::sqlite().await;
    raw::execute("CREATE TABLE cur_f (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.scope(async {
        assert!(loco_orm::now().unwrap() <= db.now());
        loco_orm::transaction(async |tx| {
            raw::execute("INSERT INTO cur_f VALUES (1)")
                .run()
                .on(tx)
                .await?;
            // A block inside joins the outer one: its failure rolls back the insert above too.
            loco_orm::transaction(async |inner| {
                assert_eq!(inner.transaction_uuid(), tx.transaction_uuid());
                Ok::<_, Error>(())
            })
            .await
        })
        .await
        .unwrap();
        assert_eq!(count("cur_f").await.unwrap(), 1);
        let out: Result<(), Error> = loco_orm::transaction(async |tx| {
            raw::execute("INSERT INTO cur_f VALUES (2)")
                .run()
                .on(tx)
                .await?;
            Err(Error::RolledBack)
        })
        .await;
        assert!(matches!(out, Err(Error::RolledBack)));
        assert_eq!(count("cur_f").await.unwrap(), 1);
    })
    .await;
}

/// Two tasks, each in its own `Db::scope`, write through the ambient calls (`transaction`,
/// `Current`) at the same time; each row lands in its own database, and a nested block joins the
/// transaction of its own task only.
async fn scopes_do_not_cross(a: Db, b: Db) {
    for db in [&a, &b] {
        raw::execute("CREATE TABLE cur_iso (tag TEXT NOT NULL)")
            .run()
            .on(db)
            .await
            .unwrap();
    }
    let write = |db: Db, tag: &'static str| {
        tokio::spawn(async move {
            db.clone()
                .scope(async move {
                    for _ in 0..20 {
                        loco_orm::transaction(async |tx| {
                            let outer = tx.transaction_uuid();
                            tokio::task::yield_now().await;
                            raw::execute(&format!("INSERT INTO cur_iso VALUES ('{tag}')"))
                                .run()
                                .on(&Current::get()?)
                                .await?;
                            loco_orm::transaction(async |inner| {
                                assert_eq!(inner.transaction_uuid(), outer);
                                assert_eq!(Current::get()?.transaction_uuid(), outer);
                                Ok::<_, Error>(())
                            })
                            .await
                        })
                        .await
                        .unwrap();
                        tokio::task::yield_now().await;
                    }
                })
                .await;
        })
    };
    let (ra, rb) = tokio::join!(write(a.clone(), "a"), write(b.clone(), "b"));
    ra.unwrap();
    rb.unwrap();
    for (db, tag) in [(&a, "a"), (&b, "b")] {
        let rows: Vec<(String, i64)> = raw::query("SELECT tag, count(*) FROM cur_iso GROUP BY tag")
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(rows, [(tag.to_owned(), 20)]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_scopes_on_two_sqlite_files_do_not_cross() {
    let pid = std::process::id();
    let [pa, pb] = ["a", "b"].map(|n| scratch::path(format!("loco-orm-cur-iso-{n}-{pid}.db")));
    let url = |p: &scratch::Scratch| format!("sqlite://{}", p.display());
    let a = Db::connect(&url(&pa)).await.unwrap();
    let b = Db::connect(&url(&pb)).await.unwrap();
    scopes_do_not_cross(a, b).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_scopes_on_two_pg_schemas_do_not_cross() {
    let (Some(a), Some(b)) = (common::pg("cur_iso_a").await, common::pg("cur_iso_b").await) else {
        return;
    };
    scopes_do_not_cross(a, b).await;
}

/// `.on(&db)` inside a transaction block open on that same `db` joins the block and rolls back
/// with it; a replica of it, or another `Db`, runs outside the block.
async fn on_joins_only_its_own_db(a: Db, b: Db) {
    for db in [&a, &b] {
        raw::execute("CREATE TABLE cur_on (n INTEGER)")
            .run()
            .on(db)
            .await
            .unwrap();
    }
    let count = async |db: &Db| -> i64 {
        let (n,): (i64,) = raw::query("SELECT count(*) FROM cur_on")
            .one()
            .on(db)
            .await
            .unwrap();
        n
    };
    let out: Result<(), Error> = a
        .transaction(async |tx| {
            raw::execute("INSERT INTO cur_on VALUES (1)")
                .run()
                .on(&a)
                .await?;
            let (inside,): (i64,) = raw::query("SELECT count(*) FROM cur_on")
                .one()
                .on(tx)
                .await?;
            assert_eq!(inside, 1);
            let (outside,): (i64,) = raw::query("SELECT count(*) FROM cur_on")
                .one()
                .on(&a.replica())
                .await?;
            assert_eq!(outside, 0);
            raw::execute("INSERT INTO cur_on VALUES (2)")
                .run()
                .on(&b)
                .await?;
            Err(Error::RolledBack)
        })
        .await;
    assert!(matches!(out, Err(Error::RolledBack)), "{out:?}");
    assert_eq!(count(&a).await, 0);
    assert_eq!(count(&b).await, 1);
}

#[tokio::test]
async fn on_joins_only_its_own_sqlite_db() {
    let pid = std::process::id();
    let [pa, pb] = ["a", "b"].map(|n| scratch::path(format!("loco-orm-cur-on-{n}-{pid}.db")));
    let url = |p: &scratch::Scratch| format!("sqlite://{}", p.display());
    let a = Db::connect(&url(&pa)).await.unwrap();
    let b = Db::connect(&url(&pb)).await.unwrap();
    on_joins_only_its_own_db(a, b).await;
}

#[tokio::test]
async fn on_joins_only_its_own_pg_db() {
    let (Some(a), Some(b)) = (common::pg("cur_on_a").await, common::pg("cur_on_b").await) else {
        return;
    };
    on_joins_only_its_own_db(a, b).await;
}
