//! The executor statements run on when none is named: the enclosing `Db::scope`, the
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

async fn add(n: i64) -> loco_orm::Result<()> {
    raw::execute(&format!("INSERT INTO cur_n VALUES ({n})"))
        .run()
        .await?;
    Ok(())
}

/// Rails' nested `transaction`: the inner block joins, so an error the outer block handles
/// leaves the inner block's rows. `tx.transaction` (`requires_new: true`) undoes them.
/// `transaction_with` runs in a transaction of its own, and joins an open one.
async fn nested_free_transactions(db: Db) {
    db.scope(async {
        raw::execute("CREATE TABLE cur_n (n BIGINT)")
            .run()
            .await
            .unwrap();
        loco_orm::transaction(async |tx| {
            let joined: Result<(), Error> = loco_orm::transaction(async |_| {
                add(1).await?;
                Err(Error::RolledBack)
            })
            .await;
            assert!(matches!(joined, Err(Error::RolledBack)));
            let savepoint: Result<(), Error> = tx
                .transaction(async |_| {
                    add(2).await?;
                    Err(Error::RolledBack)
                })
                .await;
            assert!(matches!(savepoint, Err(Error::RolledBack)));
            loco_orm::transaction_with(loco_orm::TxOptions::new(), async |inner| {
                assert_eq!(inner.transaction_uuid(), tx.transaction_uuid());
                add(3).await
            })
            .await
        })
        .await
        .unwrap();
        assert_eq!(count("cur_n").await.unwrap(), 2);

        let out: Result<(), Error> =
            loco_orm::transaction_with(loco_orm::TxOptions::new().immediate(), async |_| {
                add(4).await?;
                Err(Error::RolledBack)
            })
            .await;
        assert!(matches!(out, Err(Error::RolledBack)));
        assert_eq!(count("cur_n").await.unwrap(), 2);
    })
    .await;
}

#[tokio::test]
async fn nested_free_transactions_sqlite() {
    nested_free_transactions(common::sqlite().await).await;
}

#[tokio::test]
async fn nested_free_transactions_pg() {
    let Some(db) = common::pg("nested_free_transactions").await else {
        return;
    };
    nested_free_transactions(db).await;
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

/// A transaction on a routed handle that prevents writes is the ambient executor inside its block,
/// guard included: a write that names no executor is refused there, not sent around the guard.
async fn guarded_transaction_is_ambient(db: Db) {
    use loco_orm::{Base, Registry, Scope, ShardKey};
    raw::execute("CREATE TABLE cur_guard (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let registry = Registry::new().connect(Base("primary"), ShardKey::DEFAULT, db.clone());
    let prevented = registry
        .route(Base("primary"), &Scope::new().preventing_writes(true))
        .unwrap();
    let out: Result<(), Error> = prevented
        .transaction(async |_tx| {
            assert_eq!(count("cur_guard").await?, 0);
            raw::execute("INSERT INTO cur_guard VALUES (1)")
                .run()
                .await?;
            Ok(())
        })
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    let (n,): (i64,) = raw::query("SELECT count(*) FROM cur_guard")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn guarded_transaction_is_ambient_sqlite() {
    guarded_transaction_is_ambient(common::sqlite().await).await;
}

#[tokio::test]
async fn guarded_transaction_is_ambient_pg() {
    let Some(db) = common::pg("cur_guard").await else {
        return;
    };
    guarded_transaction_is_ambient(db).await;
}

/// `db.cached(..)` and `disable_referential_integrity_pinned(..)` make their handle the ambient
/// executor: a repeated read naming no executor is answered from the cache, and a statement naming
/// none runs on the pinned connection (it sees that connection's temporary table).
async fn cached_and_pinned_are_ambient(db: Db) {
    raw::execute("CREATE TABLE cur_cache (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.cached(async |cache| {
        assert_eq!(count("cur_cache").await.unwrap(), 0);
        assert_eq!(count("cur_cache").await.unwrap(), 0);
        assert_eq!(cache.stats().hits, 1, "{:?}", cache.stats());
    })
    .await;

    let out: Result<i64, Error> =
        loco_orm::integrity::disable_referential_integrity_pinned(&db, async |conn| {
            raw::execute("CREATE TEMPORARY TABLE cur_pinned (n INTEGER)")
                .run()
                .on(conn)
                .await?;
            raw::execute("INSERT INTO cur_pinned VALUES (1)")
                .run()
                .await?;
            count("cur_pinned").await
        })
        .await;
    assert_eq!(out.unwrap(), 1);
}

#[tokio::test]
async fn cached_and_pinned_are_ambient_sqlite() {
    cached_and_pinned_are_ambient(common::sqlite().await).await;
}

#[tokio::test]
async fn cached_and_pinned_are_ambient_pg() {
    let Some(db) = common::pg("cur_cache").await else {
        return;
    };
    cached_and_pinned_are_ambient(db).await;
}

/// A write through a reading executor is `Error::ReadOnly` and never reaches the primary: named
/// with `.on`, or ambient as `Current` inside a routed block that prevents writes.
async fn reading_executors_never_write(db: Db) {
    use loco_orm::model::ExecutorGuards;
    use loco_orm::{Base, Registry, Role, Scope, ShardKey};
    raw::execute("CREATE TABLE cur_ro (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let insert = || raw::execute("INSERT INTO cur_ro VALUES (1)").run();
    let refused = |out: Result<u64, Error>| matches!(out, Err(Error::ReadOnly { .. }));
    assert!(refused(insert().on(&db.preventing_writes()).await));

    let registry = Registry::new().connect(Base("primary"), ShardKey::DEFAULT, db.clone());
    for scope in [
        Scope::new().preventing_writes(true),
        Scope::new().role(Role::Reading),
    ] {
        let routed = registry.route(Base("primary"), &scope).unwrap();
        let out: Result<(), Error> = routed
            .transaction(async |_tx| {
                assert!(refused(insert().on(&Current::get()?).await));
                insert().await?;
                Ok(())
            })
            .await;
        assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    }
    let (n,): (i64,) = raw::query("SELECT count(*) FROM cur_ro")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn reading_executors_never_write_sqlite() {
    reading_executors_never_write(common::sqlite().await).await;
}

#[tokio::test]
async fn reading_executors_never_write_pg() {
    let Some(db) = common::pg("cur_ro").await else {
        return;
    };
    reading_executors_never_write(db).await;
}

/// Inside an open transaction, a guard or a cache over the same `Db` joins it: both read the row
/// the transaction wrote and has not committed.
async fn guard_and_cache_join_the_open_transaction(db: Db) {
    use loco_orm::model::ExecutorGuards;
    raw::execute("CREATE TABLE cur_join (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let out: Result<(), Error> = db
        .transaction(async |tx| {
            raw::execute("INSERT INTO cur_join VALUES (1)")
                .run()
                .on(tx)
                .await?;
            let read = || raw::query::<(i64,)>("SELECT count(*) FROM cur_join").one();
            assert_eq!(read().on(&db.preventing_writes()).await?.0, 1);
            let cached = db.cached(async |cache| read().on(cache).await).await?;
            assert_eq!(cached.0, 1);
            Err(Error::RolledBack)
        })
        .await;
    assert!(matches!(out, Err(Error::RolledBack)), "{out:?}");
}

#[tokio::test]
async fn guard_and_cache_join_the_open_transaction_sqlite() {
    guard_and_cache_join_the_open_transaction(common::sqlite().await).await;
}

#[tokio::test]
async fn guard_and_cache_join_the_open_transaction_pg() {
    let Some(db) = common::pg("cur_join").await else {
        return;
    };
    guard_and_cache_join_the_open_transaction(db).await;
}
