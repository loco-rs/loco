//! Statements that name no executor stay in the transaction they run under, and a callback
//! handed to a statement run with `.on(&e)` runs where its caller does. Every case runs on a
//! SQLite file (a pool of several connections) and, with `ORM_PG_URL` set, on PostgreSQL.
#![allow(clippy::unwrap_used)]

use crate::{common, scratch};
use loco_orm::prelude::*;
use loco_orm::{raw, Db, Error, TxOptions};

#[model(table_name = "sj_items")]
pub struct SjItem {
    pub id: Id<SjItem>,
    pub n: i64,
}

async fn setup(db: &Db) {
    for sql in [
        "CREATE TABLE sj_items (id BIGINT PRIMARY KEY, n BIGINT NOT NULL)",
        "CREATE TABLE sj_log (n BIGINT)",
        "INSERT INTO sj_items VALUES (1, 1), (2, 2)",
    ] {
        raw::execute(sql).run().on(db).await.unwrap();
    }
}

async fn logged(db: &Db) -> i64 {
    let (n,): (i64,) = raw::query("SELECT count(*) FROM sj_log")
        .one()
        .on(db)
        .await
        .unwrap();
    n
}

async fn log() -> loco_orm::Result<()> {
    raw::execute("INSERT INTO sj_log VALUES (1)").run().await?;
    Ok(())
}

async fn sqlite_pair(tag: &str) -> (Db, Db, [scratch::Scratch; 2]) {
    let pid = std::process::id();
    let paths = ["a", "b"].map(|n| scratch::path(format!("loco-orm-sj-{tag}-{n}-{pid}.db")));
    let url = |p: &scratch::Scratch| format!("sqlite://{}", p.display());
    let a = Db::connect(&url(&paths[0])).await.unwrap();
    let b = Db::connect(&url(&paths[1])).await.unwrap();
    (a, b, paths)
}

/// `find_each(..).on(&b)` inside `a`'s scope: the rows come from `b`, the callback's own
/// statements go to `a`, as every statement the caller runs does.
async fn callbacks_run_in_the_callers_scope(a: Db, b: Db) {
    setup(&a).await;
    setup(&b).await;
    Box::pin(a.scope(async {
        let n = SjItem::query()
            .find_each(async |_item| log().await)
            .on(&b)
            .await
            .unwrap();
        assert_eq!(n, 2);
        SjItem::query()
            .find_in_batches(async |_rows| log().await)
            .on(&b)
            .await
            .unwrap();
        SjItem::query()
            .in_batches()
            .each(async |_batch| log().await)
            .on(&b)
            .await
            .unwrap();
        SjItem::query()
            .in_batches()
            .each_record(async |_item| log().await)
            .on(&b)
            .await
            .unwrap();
    }))
    .await;
    assert_eq!(logged(&a).await, 6);
    assert_eq!(logged(&b).await, 0);
}

#[tokio::test]
async fn callbacks_run_in_the_callers_scope_sqlite() {
    let (a, b, _paths) = sqlite_pair("cb").await;
    Box::pin(callbacks_run_in_the_callers_scope(a, b)).await;
}

#[tokio::test]
async fn callbacks_run_in_the_callers_scope_pg() {
    let (Some(a), Some(b)) = (common::pg("sj_cb_a").await, common::pg("sj_cb_b").await) else {
        return;
    };
    Box::pin(callbacks_run_in_the_callers_scope(a, b)).await;
}

/// `db.scope(..)` / `scope_with(..)` inside a transaction block on `db` joins the block: its
/// writes roll back with it.
async fn scope_inside_a_transaction_joins_it(db: Db) {
    setup(&db).await;
    let out: Result<(), Error> = db
        .transaction(async |_tx| {
            log().await?;
            db.scope(log()).await?;
            db.scope_with(log).await?;
            Err(Error::RolledBack)
        })
        .await;
    assert!(matches!(out, Err(Error::RolledBack)), "{out:?}");
    assert_eq!(logged(&db).await, 0);
}

#[tokio::test]
async fn scope_inside_a_transaction_joins_it_sqlite() {
    let (a, _b, _paths) = sqlite_pair("sc").await;
    scope_inside_a_transaction_joins_it(a).await;
}

#[tokio::test]
async fn scope_inside_a_transaction_joins_it_pg() {
    let Some(db) = common::pg("sj_sc").await else {
        return;
    };
    scope_inside_a_transaction_joins_it(db).await;
}

/// `db.transaction(..)` nested in an open block on `db` joins it (Rails): one connection, and
/// the outer block's rollback takes the inner block's rows. Under a `joinable(false)` block it
/// is a savepoint: its own error undoes only its rows.
async fn nested_transaction_joins(db: Db) {
    setup(&db).await;
    let out: Result<(), Error> = db
        .transaction(async |outer| {
            log().await?;
            db.transaction(async |inner| {
                assert_eq!(inner.transaction_uuid(), outer.transaction_uuid());
                log().await
            })
            .await?;
            db.transaction_with(TxOptions::new(), async |_| log().await)
                .await?;
            Err(Error::RolledBack)
        })
        .await;
    assert!(matches!(out, Err(Error::RolledBack)), "{out:?}");
    assert_eq!(logged(&db).await, 0);

    db.transaction_with(TxOptions::new().joinable(false), async |_outer| {
        log().await?;
        let inner: Result<(), Error> = db
            .transaction(async |_| {
                log().await?;
                Err(Error::RolledBack)
            })
            .await;
        assert!(matches!(inner, Err(Error::RolledBack)), "{inner:?}");
        db.transaction(async |inner| {
            log().await?;
            inner.set_rollback_only();
            Ok::<_, Error>(())
        })
        .await?;
        db.transaction(async |_| log().await).await
    })
    .await
    .unwrap();
    assert_eq!(logged(&db).await, 2);
}

#[tokio::test]
async fn nested_transaction_joins_sqlite() {
    let (a, _b, _paths) = sqlite_pair("tx").await;
    nested_transaction_joins(a).await;
}

#[tokio::test]
async fn nested_transaction_joins_pg() {
    let Some(db) = common::pg("sj_tx").await else {
        return;
    };
    nested_transaction_joins(db).await;
}

#[model(table_name = "sj_hooked", callbacks)]
pub struct SjHooked {
    pub id: Id<SjHooked>,
    pub n: i64,
}

impl Callbacks for SjHooked {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> loco_orm::Result<()> {
        Err(Error::aborted::<Self>(op))
    }
}

/// The write guarantees hold for statements that name no executor: a prelude `transaction`
/// inside a write-preventing block stays guarded; a replica refuses `INSERT .. RETURNING`; a
/// hooked create on a held connection with no transaction open is refused, not half-written.
async fn writes_keep_their_guarantees(db: Db) {
    use loco_orm::{Base, Registry, Scope, ShardKey};
    setup(&db).await;
    raw::execute("CREATE TABLE sj_hooked (id BIGINT PRIMARY KEY, n BIGINT NOT NULL)")
        .run()
        .on(&db)
        .await
        .unwrap();

    let registry = Registry::new().connect(Base("primary"), ShardKey::DEFAULT, db.clone());
    let prevented = registry
        .route(Base("primary"), &Scope::new().preventing_writes(true))
        .unwrap();
    let out: Result<(), Error> = prevented
        .transaction(async |_| loco_orm::transaction(async |_| log().await).await)
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");

    let out: Result<(i64,), Error> = raw::query("INSERT INTO sj_log VALUES (1) RETURNING n")
        .one()
        .on(&db.replica())
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    assert_eq!(logged(&db).await, 0);

    let out: Result<(), Error> =
        loco_orm::integrity::disable_referential_integrity_pinned(&db, async |_conn| {
            SjHooked::new()
                .set(SjHooked::id, Id::new(1))
                .set(SjHooked::n, 1)
                .create()
                .await?;
            Ok(())
        })
        .await;
    assert!(out.is_err(), "{out:?}");
    let (n,): (i64,) = raw::query("SELECT count(*) FROM sj_hooked")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn writes_keep_their_guarantees_sqlite() {
    let (a, _b, _paths) = sqlite_pair("wg").await;
    writes_keep_their_guarantees(a).await;
}

#[tokio::test]
async fn writes_keep_their_guarantees_pg() {
    let Some(db) = common::pg("sj_wg").await else {
        return;
    };
    writes_keep_their_guarantees(db).await;
}

/// Outside every scope a statement that names no executor fails, and says how to name one.
#[tokio::test]
async fn outside_a_scope_names_the_way_out() {
    let (_a, _b, _paths) = sqlite_pair("df").await;
    let outside = tokio::spawn(async { Current::get().err().map(|e| e.to_string()) });
    let message = outside.await.unwrap().expect("no database in scope");
    assert!(
        message.contains("db.scope(..)") && message.contains(".on(&db)"),
        "{message}"
    );
}

#[model(table_name = "sj_committed", callbacks)]
pub struct SjCommitted {
    pub id: Id<SjCommitted>,
    pub n: i64,
}

static BEFORE_COMMIT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Callbacks for SjCommitted {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_commit(|_, _| {
            BEFORE_COMMIT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
    }
}

/// A savepoint and the `Current` taken inside it name the same transaction; a `Current` kept
/// past its block fails the commit before any `before_commit` callback runs.
async fn blocks_keep_their_identity(db: Db) {
    raw::execute("CREATE TABLE sj_committed (id BIGINT PRIMARY KEY, n BIGINT NOT NULL)")
        .run()
        .on(&db)
        .await
        .unwrap();

    db.transaction(async |tx| {
        tx.transaction(async |sp| {
            let own = sp.transaction_uuid();
            assert!(own.is_some());
            assert_eq!(Current::get()?.transaction_uuid(), own);
            assert_eq!(sp.transaction_uuid(), own);
            Ok::<_, Error>(())
        })
        .await
    })
    .await
    .unwrap();

    // A nested `db.transaction` under a non-joinable block is a savepoint: its own UUID.
    db.transaction_with(TxOptions::new().joinable(false), async |outer| {
        let outer_id = outer.transaction_uuid();
        db.transaction(async |inner| {
            let own = inner.transaction_uuid();
            assert!(own.is_some());
            assert_ne!(own, outer_id);
            assert_eq!(Current::get()?.transaction_uuid(), own);
            Ok::<_, Error>(())
        })
        .await
    })
    .await
    .unwrap();

    let mut kept = None;
    BEFORE_COMMIT.store(0, std::sync::atomic::Ordering::Relaxed);
    let out: Result<(), Error> = db
        .transaction(async |_| {
            SjCommitted::new()
                .set(SjCommitted::id, Id::new(1))
                .set(SjCommitted::n, 1)
                .create()
                .await?;
            kept = Some(Current::get()?);
            Ok(())
        })
        .await;
    assert!(matches!(out, Err(Error::Configuration(_))), "{out:?}");
    assert_eq!(BEFORE_COMMIT.load(std::sync::atomic::Ordering::Relaxed), 0);
    drop(kept);
    let (n,): (i64,) = raw::query("SELECT count(*) FROM sj_committed")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn blocks_keep_their_identity_sqlite() {
    let (a, _b, _paths) = sqlite_pair("id").await;
    blocks_keep_their_identity(a).await;
}

#[tokio::test]
async fn blocks_keep_their_identity_pg() {
    let Some(db) = common::pg("sj_id").await else {
        return;
    };
    blocks_keep_their_identity(db).await;
}

/// The prelude `transaction` block has a transaction's surface: commit and rollback callbacks,
/// `set_rollback_only`, nested blocks and `with_lock`, all under the block's write guard.
async fn prelude_block_has_a_transactions_surface(db: Db) {
    use loco_orm::{Base, Registry, Scope, ShardKey};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    setup(&db).await;
    let committed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&committed);
    db.scope(async {
        loco_orm::transaction(async |c| {
            c.after_commit(move || flag.store(true, Ordering::Relaxed));
            c.after_rollback(|| panic!("the transaction committed"));
            log().await?;
            let _ = c
                .transaction(async |inner| {
                    log().await?;
                    inner.set_rollback_only();
                    Ok::<_, Error>(())
                })
                .await;
            let item = SjItem::find(Id::new(1)).await?;
            c.with_lock(&item, TxOptions::default(), async |_, locked: SjItem| {
                assert_eq!(locked.n, 1);
                log().await
            })
            .await?;
            Ok::<_, Error>(())
        })
        .await
    })
    .await
    .unwrap();
    assert!(committed.load(Ordering::Relaxed));
    assert_eq!(logged(&db).await, 2);
    // `transaction_with` on the prelude block: a savepoint inside, a new transaction outside.
    db.scope(async {
        loco_orm::transaction(async |c| {
            c.transaction_with(TxOptions::new().joinable(false), async |inner| {
                log().await?;
                inner.set_rollback_only();
                Ok::<_, Error>(())
            })
            .await
        })
        .await?;
        Current::get()?
            .transaction_with(TxOptions::default(), async |c| {
                assert!(c.transaction_uuid().is_some());
                log().await
            })
            .await
    })
    .await
    .unwrap();
    assert_eq!(logged(&db).await, 3);

    let registry = Registry::new().connect(Base("primary"), ShardKey::DEFAULT, db.clone());
    let prevented = registry
        .route(Base("primary"), &Scope::new().preventing_writes(true))
        .unwrap();
    let out: Result<(), Error> = prevented
        .transaction(async |_| {
            loco_orm::transaction(async |c| c.transaction(async |_| log().await).await).await
        })
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    assert_eq!(logged(&db).await, 3);
}

#[tokio::test]
async fn prelude_block_has_a_transactions_surface_sqlite() {
    let (a, _b, _paths) = sqlite_pair("pb").await;
    prelude_block_has_a_transactions_surface(a).await;
}

#[tokio::test]
async fn prelude_block_has_a_transactions_surface_pg() {
    let Some(db) = common::pg("sj_pb").await else {
        return;
    };
    prelude_block_has_a_transactions_surface(db).await;
}

/// `Db::sync_scope` names the database for synchronous code, and joins a block open on it.
#[tokio::test]
async fn sync_scope_names_the_database() {
    let (a, b, _paths) = sqlite_pair("ss").await;
    setup(&a).await;
    setup(&b).await;
    let current = b.sync_scope(Current::get).unwrap();
    raw::execute("INSERT INTO sj_log VALUES (1)")
        .run()
        .on(&current)
        .await
        .unwrap();
    assert_eq!((logged(&a).await, logged(&b).await), (0, 1));
    a.transaction(async |tx| {
        let joined = a.sync_scope(Current::get)?;
        assert_eq!(joined.transaction_uuid(), tx.transaction_uuid());
        assert_eq!(b.sync_scope(Current::get)?.transaction_uuid(), None);
        tx.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

/// `Current::savepoint` opens a named savepoint in the transaction statements run in.
async fn current_names_savepoints(db: Db) {
    setup(&db).await;
    db.scope(async {
        loco_orm::transaction(async |c| {
            let sp = c.savepoint("first").await?;
            log().await?;
            sp.rollback_to().await?;
            log().await?;
            sp.release().await?;
            Ok::<_, Error>(())
        })
        .await
    })
    .await
    .unwrap();
    assert_eq!(logged(&db).await, 1);
    let out = db
        .scope(async { Current::get()?.savepoint("outside").await.map(|_| ()) })
        .await;
    assert!(matches!(out, Err(Error::Configuration(_))), "{out:?}");
}

#[tokio::test]
async fn current_names_savepoints_sqlite() {
    let (a, _b, _paths) = sqlite_pair("sp").await;
    current_names_savepoints(a).await;
}

#[tokio::test]
async fn current_names_savepoints_pg() {
    let Some(db) = common::pg("sj_sp").await else {
        return;
    };
    current_names_savepoints(db).await;
}
