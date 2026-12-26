//! D3017: `transactions_test.rb` rows that were `na(R17)` and observe the state of a record
//! after a rolled-back transaction. A typed draft is consumed by `create` and a saved record is
//! an immutable value, so Rails' restored `new_record?` / `persisted?` / `id` are read from the
//! database: no row was kept (or the old row is still there), exactly what the restore guarantees.

use loco_orm::raw;
use loco_orm_conformance::ar::tx::{arm, Plan, TxTopic};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::oracle::{check_passes, known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::CpkBook;

const FIXTURES: &[&str] = &[
    "topics",
    "developers",
    "authors",
    "author_addresses",
    "posts",
];

#[model(table_name = "movies")]
pub struct ValidatedMovie {
    #[primary_key]
    pub movieid: i64,
    #[validate(presence)]
    pub name: Option<String>,
}

/// `Topic.transaction { write; raise ActiveRecord::Rollback }`.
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

async fn count(tx: &Transaction<'_>) -> usize {
    Topic::query().all().on(tx).await.unwrap().len()
}

#[tokio::test]
async fn transactions__test_transaction_does_not_apply_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let fifth = Topic::find(Id::new(5)).on(&tx).await.unwrap();
    // `Topic.where.not(id: fifth.id).transaction { Topic.find(fifth.id) }`: a transaction on a
    // relation does not carry the relation's scope into its block.
    let inside = tx
        .transaction(async |sp| Topic::find(fifth.id).on(sp).await)
        .await;
    check_passes("L228", inside.is_ok());
}

#[tokio::test]
async fn transactions__test_persisted_in_a_model_with_custom_primary_key_after_failed_save() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let saved = ValidatedMovie::new().create().on(&tx).await;
    let rows = ValidatedMovie::query().count().on(&tx).await.unwrap();
    // The failed save wrote no row.
    check(
        "L401",
        &(matches!(saved, Err(Error::Validation(_))) && rows == 0),
    );
}

#[tokio::test]
async fn transactions__test_raising_exception_in_nested_transaction_restore_state_in_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = count(&tx).await;
    // `def topic.after_save_for_transaction; raise "Make the transaction rollback"; end`.
    arm(Plan {
        raise_after_save: Some("Make the transaction rollback"),
        ..Plan::default()
    });
    let raised: Result<()> = tx
        .transaction(async |sp| {
            TxTopic::new().create().on(sp).await?;
            Ok(())
        })
        .await;
    arm(Plan::default());
    check_err("L640", &raised);
    // `assert_predicate topic, :new_record?`: the insert was rolled back, no row was kept.
    check("L644", &(count(&tx).await == before));
}

#[tokio::test]
async fn transactions__test_restore_active_record_state_for_all_records_in_a_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::find(Id::new(1)).on(&tx).await.unwrap();
    let second = Topic::find(Id::new(2)).on(&tx).await.unwrap();
    let _before = count(&tx).await;
    let mut ids = Vec::new();
    tx.transaction(async |sp| {
        let mut saved = Vec::new();
        for title in ["test_1", "test_2", "test_3"] {
            saved.push(Topic::new().set(Topic::title, title).create().on(sp).await);
        }
        check("L1106", &saved[0].is_ok());
        check("L1107", &saved[1].is_ok());
        check("L1108", &saved[2].is_ok());
        let saved: Vec<Topic> = saved.into_iter().map(|t| t.unwrap()).collect();
        first.clone().change().update().on(sp).await.unwrap();
        second.clone().destroy().on(sp).await.unwrap();
        check("L1111", &Topic::find(saved[0].id).on(sp).await.is_ok());
        check_held("L1112", &["refute_nil"], *saved[0].id.get() > 0);
        check("L1113", &Topic::find(saved[1].id).on(sp).await.is_ok());
        check_held("L1114", &["refute_nil"], *saved[1].id.get() > 0);
        check("L1115", &Topic::find(saved[2].id).on(sp).await.is_ok());
        check_held("L1116", &["refute_nil"], *saved[2].id.get() > 0);
        check("L1117", &Topic::find(first.id).on(sp).await.is_ok());
        check("L1118", &first.id);
        check("L1119", &Topic::find(second.id).on(sp).await.is_err());
        ids = saved.iter().map(|t| t.id).collect();
        sp.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    // After the rollback the three drafts left no row and no key, the first row is still there
    // and the destroyed second one is back.
    check("L1123", &Topic::find(ids[0]).on(&tx).await.is_ok());
    check(
        "L1124",
        &Topic::find(ids[0]).on(&tx).await.ok().map(|t| t.id),
    );
    check("L1125", &Topic::find(ids[1]).on(&tx).await.is_ok());
    check(
        "L1126",
        &Topic::find(ids[1]).on(&tx).await.ok().map(|t| t.id),
    );
    check("L1127", &Topic::find(ids[2]).on(&tx).await.is_ok());
    check(
        "L1128",
        &Topic::find(ids[2]).on(&tx).await.ok().map(|t| t.id),
    );
    check("L1129", &Topic::find(first.id).on(&tx).await.is_ok());
    check("L1130", &first.id);
    check("L1131", &Topic::find(second.id).on(&tx).await.is_err());
}

#[tokio::test]
async fn transactions__test_restore_new_record_after_double_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = count(&tx).await;
    rollback_after(&tx, async |sp| {
        let topic = Topic::new().create().on(sp).await?;
        topic.change().update().on(sp).await
    })
    .await;
    let after = Topic::query().all().on(&tx).await.unwrap();
    check(
        "L1158",
        &(after.len() > before).then(|| after.last().map(|t| t.id)),
    );
    check("L1159", &(after.len() == before));
}

#[tokio::test]
async fn transactions__test_dont_restore_new_record_in_subsequent_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = tx
        .transaction(async |sp| {
            let topic = Topic::new().create().on(sp).await?;
            topic.change().update().on(sp).await
        })
        .await
        .unwrap();
    rollback_after(&tx, async |sp| topic.clone().change().update().on(sp).await).await;
    // The record was committed by the first block: the rolled-back second one does not undo it.
    check("L1175", &Topic::find(topic.id).on(&tx).await.is_ok());
    check("L1176", &Topic::find(topic.id).on(&tx).await.is_ok());
}

#[tokio::test]
async fn transactions__test_restore_previously_new_record_after_double_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Topic::new().create_saved().on(&tx).await.unwrap();
    let mut in_block = None;
    rollback_after(&tx, async |sp| {
        let first = (*created).clone().change().update_saved().on(sp).await?;
        let second = first.into_record().change().update_saved().on(sp).await?;
        in_block = Some(second.saved_change_to_attribute(Topic::id));
        Ok(())
    })
    .await;
    // `previously_new_record?` is "the last write changed the key". The two saves in the block
    // are not a create; after the rollback the last write that counts is the create again.
    let kept = Topic::find(created.id).on(&tx).await.is_ok();
    check(
        "L1188",
        &(created.saved_change_to_attribute(Topic::id) && in_block == Some(false) && kept),
    );
}

#[tokio::test]
async fn transactions__test_restore_composite_id_after_rollback() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut in_block = None;
    rollback_after(&tx, async |sp| {
        let moved = book
            .clone()
            .change()
            .rekey((42, 42))
            .update()
            .on(sp)
            .await?;
        in_block = Some((moved.author_id, moved.id));
        Ok(())
    })
    .await;
    let kept = CpkBook::query().all().on(&tx).await.unwrap();
    let key: Vec<i32> = kept
        .iter()
        .find(|b| b.title == book.title && in_block == Some((42, 42)))
        .map(|b| vec![b.author_id, b.id])
        .unwrap_or_default();
    check("L1199", &key);
}

#[tokio::test]
async fn transactions__test_checking_in_connection_reenables_lazy_transactions() {
    // `Db::raw_connection` switches lazy transactions off for the whole pool, and giving the
    // connection back does not switch them on again.
    if known_gap(OracleDialect::Sqlite, "raw-connection-lazy-again")
        || known_gap(OracleDialect::Postgres, "raw-connection-lazy-again")
    {
        return;
    }
    let cx = Cx::isolated_file(FIXTURES).await;
    drop(cx.db().raw_connection());
    let ((), sql, control) = loco_orm_conformance::sql::capture_counted(async {
        cx.db()
            .transaction(async |_| Ok::<_, Error>(()))
            .await
            .unwrap();
    })
    .await;
    // Rails counts `BEGIN` and `COMMIT` too.
    check("L1575", &(sql.statements.len() + control));
}
