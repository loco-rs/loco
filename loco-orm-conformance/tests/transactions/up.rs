//! `transactions_test.rb` rows on what a rollback does to the records written inside it, nested blocks
//! and creates that fail included. A write's `Saved` knows whether the write still stands (D6200);
//! a create that fails returns none, so those rows ask the draft that was saved (D6201).
#![allow(non_snake_case)]

use loco_orm::{Build, Saved};
use loco_orm_conformance::ar::tx::{self, CreateRaise, Plan, TxTopic};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

fn message<T>(result: &Result<T>) -> Option<String> {
    match result {
        Err(Error::Configuration(message)) => Some(message.clone()),
        _ => None,
    }
}

/// The draft a test saved, looked at after its create failed.
struct Failed {
    persisted: bool,
    id: Option<Id<TxTopic>>,
    has_id: bool,
}

/// `new_topic.persisted?`, `.id` and `.has_attribute?(:id)` after the failed `save`: the draft the test
/// still holds has no key, the save answered no record and the title is not in the table (D6201).
async fn after_failed_save(
    draft: &Build<TxTopic>,
    saved: &Result<Saved<TxTopic>>,
    tx: &impl Primary,
) -> Failed {
    let title = TxTopic::title.eq("A new topic");
    let kept = TxTopic::filter(title).exists().on(tx).await.unwrap();
    let record = draft.clone().new_record(tx).await.unwrap();
    Failed {
        persisted: kept || saved.is_ok() || record.primary_key_values_present(),
        id: record.get(TxTopic::id),
        has_id: record.attributes().iter().any(|(name, _)| *name == "id"),
    }
}

/// `topic.save` of the draft, inside the save's own transaction.
async fn save(draft: &Build<TxTopic>, tx: &Transaction<'_>) -> Result<Saved<TxTopic>> {
    let draft = draft.clone();
    tx.transaction(async |sp| draft.create_saved().on(sp).await)
        .await
}

/// `Topic.new(title:)` and its `save!`.
async fn create(title: &str, db: &impl Primary) -> Result<Saved<Topic>> {
    let topic = Topic::new().set(Topic::title, title);
    topic.create_saved().on(db).await
}

#[tokio::test]
async fn transactions__test_callback_rollback_in_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_save: Some("Make the transaction rollback"),
        ..Plan::default()
    });
    let new_topic = TxTopic::new()
        .set(TxTopic::title, "A new topic")
        .set(TxTopic::author_name, "Ben")
        .set(TxTopic::author_email_address, "ben@example.com")
        .set(TxTopic::content, "Have a nice day")
        .set(TxTopic::approved, true);
    // "Make sure the second save gets the after_create callback called."
    for _ in 0..2 {
        let saved = save(&new_topic, &tx).await;
        let after = after_failed_save(&new_topic, &saved, &tx).await;
        let said = message(&saved);
        check_err("L733", &saved.map(drop));
        check("L734", &said);
        check("L735", &!after.persisted);
        check("L737", &after.id);
        check("L741", &after.has_id);
    }
}

/// Rails' `create` swallows the callback's `RecordInvalid` and answers an unsaved record; the typed
/// create answers the `Err`.
#[tokio::test]
async fn transactions__test_callback_rollback_in_create_with_record_invalid_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_create: Some(CreateRaise::Invalid),
        ..Plan::default()
    });
    let new_topic = TxTopic::new().set(TxTopic::title, "A new topic");
    let saved = save(&new_topic, &tx).await;
    let after = after_failed_save(&new_topic, &saved, &tx).await;
    check("L753", &after.persisted);
    check("L754", &after.id);
}

#[tokio::test]
async fn transactions__test_callback_rollback_in_create_with_rollback_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_create: Some(CreateRaise::Rollback),
        ..Plan::default()
    });
    let new_topic = TxTopic::new().set(TxTopic::title, "A new topic");
    let saved = save(&new_topic, &tx).await;
    let after = after_failed_save(&new_topic, &saved, &tx).await;
    check("L765", &after.persisted);
    check("L766", &after.id);
}

#[tokio::test]
async fn transactions__test_nested_transaction_with_new_transaction_applies_parent_state_on_rollback(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (one, two) = tx
        .transaction::<_, _, Error>(async |outer| {
            let one = create("A new topic", outer).await?;
            let two = outer
                .transaction::<_, _, Error>(async |inner| {
                    let two = create("Another new topic", inner).await?;
                    check("L793", &one.persisted());
                    check("L794", &two.persisted());
                    Ok(two)
                })
                .await?;
            outer.set_rollback_only();
            Ok((one, two))
        })
        .await
        .unwrap();
    check("L800", &!one.persisted());
    check("L801", &!two.persisted());
}

#[tokio::test]
async fn transactions__test_nested_transaction_without_new_transaction_applies_parent_state_on_rollback(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (one, two) = tx
        .transaction::<_, _, Error>(async |outer| {
            let one = create("A new topic", outer).await?;
            // A block of the pool joins the one that is open (Rails' block without `requires_new:`).
            let two = cx
                .db()
                .transaction::<_, _, Error>(async |inner| {
                    let two = create("Another new topic", inner).await?;
                    check("L814", &one.persisted());
                    check("L815", &two.persisted());
                    Ok(two)
                })
                .await?;
            outer.set_rollback_only();
            Ok((one, two))
        })
        .await
        .unwrap();
    check("L821", &!one.persisted());
    check("L822", &!two.persisted());
}

#[tokio::test]
async fn transactions__test_double_nested_transaction_applies_parent_state_on_rollback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (one, two, three) = tx
        .transaction::<_, _, Error>(async |outer| {
            let one = create("A new topic", outer).await?;
            let (two, three) = cx
                .db()
                .transaction::<_, _, Error>(async |inner| {
                    let two = create("Another new topic", inner).await?;
                    let three = cx
                        .db()
                        .transaction(async |innermost| {
                            create("Another new topic of course", innermost).await
                        })
                        .await?;
                    Ok((two, three))
                })
                .await?;
            check("L841", &one.persisted());
            check("L842", &two.persisted());
            check("L843", &three.persisted());
            outer.set_rollback_only();
            Ok((one, two, three))
        })
        .await
        .unwrap();
    check("L848", &!one.persisted());
    check("L849", &!two.persisted());
    check("L850", &!three.persisted());
}

#[tokio::test]
async fn transactions__test_rollback_for_freshly_persisted_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = create("fresh", &tx).await.unwrap();
    let destroyed = tx
        .transaction::<_, _, Error>(async |sp| {
            let destroyed = topic.dup().into_record().destroy_saved().on(sp).await?;
            sp.set_rollback_only();
            Ok(destroyed)
        })
        .await
        .unwrap();
    check("L1324", &topic.and_then(destroyed).persisted());
}
