//! D620: `transactions_test.rb` rows that were `na(R09)` and observe state after a rollback.
//!
//! Rails restores `id`/`persisted?` on the in-memory record. A typed draft is consumed by
//! `create`, so what survives a rollback is observable on the database and on the draft the
//! test still owns: no row, no value, and the existing row is still there.

use loco_orm::connection_pool::TransactionKind;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::m::Movy;

/// `Model.transaction { write; raise ActiveRecord::Rollback }`.
async fn rollback_after<T: Send>(
    tx: &Transaction<'_>,
    write: impl AsyncFnOnce(&Savepoint<'_>) -> Result<T>,
) {
    tx.transaction(async |sp| {
        write(sp).await?;
        sp.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn transactions__test_restore_id_after_rollback() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let before = Topic::query().all().on(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| Topic::new().create().on(sp).await).await;
    // `assert_nil topic.id`: no row was kept, so there is no new key to read.
    let after = Topic::query().all().on(&tx).await.unwrap();
    check(
        "L1225",
        &(after.len() > before).then(|| after.last().map(|t| t.id.into_inner())),
    );
}

#[tokio::test]
async fn transactions__test_restore_custom_primary_key_after_rollback() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let before = Movy::query().all().on(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| {
        Movy::new().set(Movy::name, "foo").create().on(sp).await
    })
    .await;
    let after = Movy::query().all().on(&tx).await.unwrap();
    check(
        "L1236",
        &(after.len() > before).then(|| after.last().map(|m| m.movieid)),
    );
}

#[tokio::test]
async fn transactions__test_rollback_for_freshly_persisted_records() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new().create().on(&tx).await.unwrap();
    rollback_after(&tx, async |sp| topic.clone().destroy().on(sp).await).await;
    // `assert_predicate topic, :persisted?`: the destroy was rolled back, the row is there.
    check("L1324", &Topic::find(topic.id).on(&tx).await.is_ok());
}

#[tokio::test]
async fn transactions__test_savepoints_name() {
    let cx = Cx::isolated(&["topics"]).await;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            Topic::query().all_rows().delete_all().on(tx).await?;
            for key in ["L1020", "L1021"] {
                unchecked(
                    key,
                    &["assert_nil"],
                    "a Transaction is no savepoint and has no savepoint_name",
                );
            }
            tx.transaction::<_, _, Error>(async |sp| {
                Topic::query().all_rows().delete_all().on(sp).await?;
                check("L1026", &sp.savepoint_name());
                check("L1027", &sp.savepoint_name());
                sp.transaction::<_, _, Error>(async |inner| {
                    check("L1030", &inner.savepoint_name());
                    check("L1031", &inner.savepoint_name());
                    Ok(())
                })
                .await?;
                check("L1034", &sp.savepoint_name());
                check("L1035", &sp.savepoint_name());
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
}

// D622: `TransactionState`, read from the transaction or from a handle that outlives it.

/// `Topic.current_transaction` of the connection this task leases.
async fn current_kind(db: &Db) -> TransactionKind {
    let pool = db.connection_pool();
    let kind = pool.lease_connection().await.unwrap().current_transaction();
    pool.release_connection();
    kind
}

#[tokio::test]
async fn transactions__test_transaction_open() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    // `Topic.current_transaction` of a connection with none open.
    check("L18", &(current_kind(db).await == TransactionKind::Null));
    let committed = db
        .transaction::<_, _, Error>(async |tx| {
            check("L22", &(tx.state() == TransactionState::Open));
            Ok(tx.handle())
        })
        .await
        .unwrap();
    check("L25", &(committed.state() == TransactionState::Committed));
    // `raise SomeError` in the block.
    let mut rolled_back = None;
    let raised: Result<()> = db
        .transaction(async |tx| {
            check("L28/0:assert", &(tx.state() == TransactionState::Open));
            rolled_back = Some(tx.handle());
            Err(Error::Configuration("SomeError".to_owned()))
        })
        .await;
    check_held(
        "L28",
        &["assert_raises"],
        matches!(raised, Err(Error::Configuration(m)) if m == "SomeError"),
    );
    check(
        "L35",
        &(rolled_back.unwrap().state() == TransactionState::RolledBack),
    );
}

#[tokio::test]
async fn transactions__test_blank() {
    let cx = Cx::isolated(&[]).await;
    // `Topic.current_transaction` with none open is the null transaction, inside a block it is not.
    check(
        "L206",
        &(current_kind(cx.db()).await == TransactionKind::Null),
    );
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            check("L208", &(tx.state() == TransactionState::Open));
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transactions__test_transactions_state_from_rollback() {
    let cx = Cx::new(&[]).await;
    // A transaction of its own, no fixtures: `commit` really commits, so it must write nothing.
    let tx = cx.db().begin().await.unwrap();
    let handle = tx.handle();
    check("L1375", &(handle.state() == TransactionState::Open));
    check("L1376", &(handle.state() != TransactionState::RolledBack));
    check("L1377", &(handle.state() != TransactionState::Committed));
    tx.rollback().await.unwrap();
    check("L1381", &(handle.state() == TransactionState::RolledBack));
    check("L1382", &(handle.state() != TransactionState::Committed));
}

#[tokio::test]
async fn transactions__test_transactions_state_from_commit() {
    let cx = Cx::new(&[]).await;
    // A transaction of its own, no fixtures: `commit` really commits, so it must write nothing.
    let tx = cx.db().begin().await.unwrap();
    let handle = tx.handle();
    check("L1389", &(handle.state() == TransactionState::Open));
    check("L1390", &(handle.state() != TransactionState::RolledBack));
    check("L1391", &(handle.state() != TransactionState::Committed));
    tx.commit().await.unwrap();
    check("L1395", &(handle.state() != TransactionState::RolledBack));
    check("L1396", &(handle.state() == TransactionState::Committed));
}

// ---- D700: `read_attribute` after a rollback (transactions_test.rb:1263, :1274) ----------------
// `topic.read_attribute(:id)` is nil because the rolled-back insert left no key. A typed record
// has no nil key to read: what is observable is that no row was kept.

#[tokio::test]
async fn transactions__test_read_attribute_after_rollback() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let before = Topic::query().all().on(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| Topic::new().create().on(sp).await).await;
    let after = Topic::query().all().on(&tx).await.unwrap();
    check(
        "L1271",
        &(after.len() > before).then(|| after.last().map(|t| t.id.into_inner())),
    );
}

#[tokio::test]
async fn transactions__test_read_attribute_with_custom_primary_key_after_rollback() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let before = Movy::query().all().on(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| {
        Movy::new().set(Movy::name, "foo").create().on(sp).await
    })
    .await;
    let after = Movy::query().all().on(&tx).await.unwrap();
    check(
        "L1282",
        &(after.len() > before).then(|| after.last().map(|m| m.movieid)),
    );
}
