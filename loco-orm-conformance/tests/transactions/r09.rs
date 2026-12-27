//! `transactions_test.rb` rows that observe the state of a record after a rollback.
//!
//! Rails restores `id`/`persisted?` on the in-memory record. Here the value a write returns, its
//! `Saved`, knows whether that write still stands (D6200): the rows keep it and ask it, never the table.

use loco_orm::connection_pool::TransactionKind;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::m::Movy;

/// `Model.transaction { write; raise ActiveRecord::Rollback }`, and what the write returned.
async fn rollback_after<T: Send>(
    tx: &Transaction<'_>,
    write: impl AsyncFnOnce(&Savepoint<'_>) -> Result<T>,
) -> T {
    tx.transaction(async |sp| {
        let written = write(sp).await?;
        sp.set_rollback_only();
        Ok::<_, Error>(written)
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn transactions__test_restore_id_after_rollback() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = rollback_after(&tx, async |sp| Topic::new().create_saved().on(sp).await).await;
    check("L1225", &topic.current_key());
}

#[tokio::test]
async fn transactions__test_restore_custom_primary_key_after_rollback() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let movie = rollback_after(&tx, async |sp| {
        Movy::new()
            .set(Movy::name, "foo")
            .create_saved()
            .on(sp)
            .await
    })
    .await;
    check("L1236", &movie.current_key());
}

#[tokio::test]
async fn transactions__test_rollback_for_freshly_persisted_records() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new().create_saved().on(&tx).await.unwrap();
    let destroyed = rollback_after(&tx, async |sp| {
        topic.dup().into_record().destroy_saved().on(sp).await
    })
    .await;
    check("L1324", &topic.and_then(destroyed).persisted());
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

// ---- `read_attribute(:id)` after a rollback (transactions_test.rb:1263, :1274): the key of the kept value ----

#[tokio::test]
async fn transactions__test_read_attribute_after_rollback() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = rollback_after(&tx, async |sp| Topic::new().create_saved().on(sp).await).await;
    check("L1271", &topic.current_key());
}

#[tokio::test]
async fn transactions__test_read_attribute_with_custom_primary_key_after_rollback() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let movie = rollback_after(&tx, async |sp| {
        Movy::new()
            .set(Movy::name, "foo")
            .create_saved()
            .on(sp)
            .await
    })
    .await;
    check("L1282", &movie.current_key());
}
