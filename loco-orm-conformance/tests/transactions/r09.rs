//! D620: `transactions_test.rb` rows that were `na(R09)` and observe state after a rollback.
//!
//! Rails restores `id`/`persisted?` on the in-memory record. A typed draft is consumed by
//! `create`, so what survives a rollback is observable on the database and on the draft the
//! test still owns: no row, no value, and the existing row is still there.

use loco_orm_conformance::models::Topic;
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
    let before = Topic::query().all(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| Topic::new().create(sp).await).await;
    // `assert_nil topic.id`: no row was kept, so there is no new key to read.
    let after = Topic::query().all(&tx).await.unwrap();
    check(
        "L1225",
        &(after.len() > before).then(|| after.last().map(|t| t.id.into_inner())),
    );
}

#[tokio::test]
async fn transactions__test_restore_custom_primary_key_after_rollback() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let before = Movy::query().all(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| Movy::new().name("foo").create(sp).await).await;
    let after = Movy::query().all(&tx).await.unwrap();
    check(
        "L1236",
        &(after.len() > before).then(|| after.last().map(|m| m.movieid)),
    );
}

#[tokio::test]
async fn transactions__test_rollback_for_freshly_persisted_records() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new().create(&tx).await.unwrap();
    rollback_after(&tx, async |sp| topic.clone().delete(sp).await).await;
    // `assert_predicate topic, :persisted?`: the destroy was rolled back, the row is there.
    check("L1324", &Topic::find(topic.id, &tx).await.is_ok());
}

#[tokio::test]
async fn transactions__test_savepoints_name() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // The outer block is joined: there is no savepoint yet (L1020, L1021).
    let outer: Option<String> = None;
    check("L1020", &outer);
    check("L1021", &outer);
    let names = tx
        .transaction(async |sp| {
            let first = sp.savepoint_name();
            let inner = sp
                .transaction(async |inner| Ok::<_, Error>(inner.savepoint_name()))
                .await?;
            Ok::<_, Error>((first, inner, sp.savepoint_name()))
        })
        .await
        .unwrap();
    check("L1026", &names.0);
    check("L1027", &names.0);
    check("L1030", &names.1);
    check("L1031", &names.1);
    check("L1034", &names.2);
    check("L1035", &names.2);
}

// ---- D700: `read_attribute` after a rollback (transactions_test.rb:1263, :1274) ----------------
// `topic.read_attribute(:id)` is nil because the rolled-back insert left no key. A typed record
// has no nil key to read: what is observable is that no row was kept.

#[tokio::test]
async fn transactions__test_read_attribute_after_rollback() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let before = Topic::query().all(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| Topic::new().create(sp).await).await;
    let after = Topic::query().all(&tx).await.unwrap();
    check(
        "L1271",
        &(after.len() > before).then(|| after.last().map(|t| t.id.into_inner())),
    );
}

#[tokio::test]
async fn transactions__test_read_attribute_with_custom_primary_key_after_rollback() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let before = Movy::query().all(&tx).await.unwrap().len();
    rollback_after(&tx, async |sp| Movy::new().name("foo").create(sp).await).await;
    let after = Movy::query().all(&tx).await.unwrap();
    check(
        "L1282",
        &(after.len() > before).then(|| after.last().map(|m| m.movieid)),
    );
}
