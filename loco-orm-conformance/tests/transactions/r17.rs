//! `transactions_test.rb` rows that observe the state of a record after a rolled-back transaction.
//! The value a write returns, its `Saved`, knows whether the write still stands (D6200). Two saves of
//! one record are two values, taken together with `and_then`. A create that fails returns no value
//! at all: those rows ask the draft they still hold (D6201).

use loco_orm::write::PartialRow;
use loco_orm::{raw, CompositeKey, Saved};
use loco_orm_conformance::ar::tx::{arm, Plan, TxTopic};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, check_passes};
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

/// `topic_without_callbacks`: a second class on the same table.
#[model(table_name = "topics")]
pub struct PlainTopic {
    pub id: Id<PlainTopic>,
    pub title: Option<String>,
}

/// `Topic.transaction { write; raise ActiveRecord::Rollback }`, and what the write returned.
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

/// `topic = Topic.new; topic.save!; topic.save!`: one record, saved twice.
async fn saved_twice(db: &impl Primary) -> Result<Saved<Topic>> {
    let topic = Topic::new().create_saved().on(db).await?;
    saved_again(topic, db).await
}

/// `topic.save!` of a record in hand.
async fn saved_again(topic: Saved<Topic>, db: &impl Primary) -> Result<Saved<Topic>> {
    let again = topic
        .dup()
        .into_record()
        .change()
        .update_saved()
        .on(db)
        .await?;
    Ok(topic.and_then(again))
}

/// `record.persisted?` of a draft whose create failed: the draft took a key, or the create answered a
/// record after all (D6201).
async fn stored<M: Keyed>(
    draft: impl PartialRow<M>,
    saved: &Result<Saved<M>>,
    tx: &impl Primary,
) -> bool {
    let draft = draft.new_record(tx).await.unwrap();
    draft.primary_key_values_present() || saved.as_ref().is_ok_and(Saved::persisted)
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
    let movie = ValidatedMovie::new();
    let saved = movie.clone().create_saved().on(&tx).await;
    let rows = ValidatedMovie::query().count().on(&tx).await.unwrap();
    check_passes("L401", !stored(movie, &saved, &tx).await && rows == 0);
}

#[tokio::test]
async fn transactions__test_raising_exception_in_nested_transaction_restore_state_in_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = TxTopic::query().count().on(&tx).await.unwrap();
    // `def topic.after_save_for_transaction; raise "Make the transaction rollback"; end`.
    arm(Plan {
        raise_after_save: Some("Make the transaction rollback"),
        ..Plan::default()
    });
    let topic = TxTopic::new();
    let raised = tx
        .transaction(async |sp| topic.clone().create_saved().on(sp).await)
        .await;
    arm(Plan::default());
    let after = TxTopic::query().count().on(&tx).await.unwrap();
    let unsaved = !stored(topic, &raised, &tx).await && after == before;
    check_err("L640", &raised.map(drop));
    check("L644", &unsaved);
}

#[tokio::test]
async fn transactions__test_restore_active_record_state_for_all_records_in_a_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = TxTopic::find(1).on(&tx).await.unwrap();
    let second = TxTopic::find(2).on(&tx).await.unwrap();
    let (one, two, three, first, second) = rollback_after(&tx, async |sp| {
        let one = TxTopic::new().set(TxTopic::title, "test_1");
        let one = one.create_saved().on(sp).await;
        check("L1106", &one.is_ok());
        let two = TxTopic::new().set(TxTopic::title, "test_2");
        let two = two.create_saved().on(sp).await;
        check("L1107", &two.is_ok());
        let three = PlainTopic::new().set(PlainTopic::title, "test_3");
        let three = three.create_saved().on(sp).await;
        check("L1108", &three.is_ok());
        let (one, two, three) = (one?, two?, three?);
        let first = first.change().update_saved().on(sp).await?;
        let second = second.destroy_saved().on(sp).await?;
        check("L1111", &one.persisted());
        check_held("L1112", &["refute_nil"], one.current_key().is_some());
        check("L1113", &two.persisted());
        check_held("L1114", &["refute_nil"], two.current_key().is_some());
        check("L1115", &three.persisted());
        check_held("L1116", &["refute_nil"], three.current_key().is_some());
        check("L1117", &first.persisted());
        check("L1118", &first.current_key());
        check("L1119", &second.destroyed());
        Ok((one, two, three, first, second))
    })
    .await;
    check("L1123", &one.persisted());
    check("L1124", &one.current_key());
    check("L1125", &two.persisted());
    check("L1126", &two.current_key());
    check("L1127", &three.persisted());
    check("L1128", &three.current_key());
    check("L1129", &first.persisted());
    check("L1130", &first.current_key());
    check("L1131", &second.destroyed());
}

#[tokio::test]
async fn transactions__test_restore_new_record_after_double_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = rollback_after(&tx, async |sp| saved_twice(sp).await).await;
    check("L1158", &topic.current_key());
    check("L1159", &topic.new_record());
}

#[tokio::test]
async fn transactions__test_dont_restore_new_record_in_subsequent_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = tx
        .transaction(async |sp| saved_twice(sp).await)
        .await
        .unwrap();
    let topic = rollback_after(&tx, async |sp| saved_again(topic, sp).await).await;
    check("L1175", &topic.persisted());
    check("L1176", &!topic.new_record());
}

#[tokio::test]
async fn transactions__test_restore_previously_new_record_after_double_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new().create_saved().on(&tx).await.unwrap();
    let topic = rollback_after(&tx, async |sp| {
        saved_again(saved_again(topic, sp).await?, sp).await
    })
    .await;
    check("L1188", &topic.previously_new_record());
}

#[tokio::test]
async fn transactions__test_restore_composite_id_after_rollback() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 2)
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    let moved = rollback_after(&tx, async |sp| {
        let change = book.dup().into_record().change().rekey((42, 42));
        change.update_saved().on(sp).await
    })
    .await;
    let key = book.and_then(moved).current_key();
    check(
        "L1199",
        &key.map(|CompositeKey((author, id))| vec![author, id]),
    );
}

#[tokio::test]
async fn transactions__test_checking_in_connection_reenables_lazy_transactions() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let conn = cx.db().acquire().await.unwrap();
    conn.raw_connection().await.unwrap();
    drop(conn);
    let conn = cx.db().acquire().await.unwrap();
    let ((), sql, control) = loco_orm_conformance::sql::capture_counted(async {
        conn.transaction(async |_| Ok(())).await.unwrap();
    })
    .await;
    // Rails counts `BEGIN` and `COMMIT` too.
    check("L1575", &(sql.statements.len() + control));
}
