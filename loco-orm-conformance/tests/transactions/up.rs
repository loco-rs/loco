//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn transaction_isolation__test_setting_isolation_when_joining_a_transaction_raises_an_error() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn transaction_isolation__test_setting_isolation_when_starting_a_nested_transaction_raises_error() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn transaction_isolation__test_starting_a_transaction_with_a_different_isolation_level_raises_an_error() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

#[tokio::test]
async fn transaction_isolation__test_invalid_isolation_level_raises_transactionisolationerror() {
    if gap("tx-options") {
        return;
    }
    unreachable!("known gap: tx-options");
}

// ---- real ports (D212 round 2) -----------------------------------------------------------------
//
// A record is an immutable value, so Rails' `persisted?` is the row's existence: the database-
// observable half is asserted under the oracle's own `persisted?` keys; only the in-memory flags
// (`frozen?`, `new_record?` of a stale object, `changes`) have no counterpart.

use loco_orm_conformance::ar::tx::{self, CreateRaise, Plan, TxTopic};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

/// Whether a topic with this title is stored (Rails' `topic.persisted?` for a created record).
async fn stored(tx: &impl Primary, title: &str) -> bool {
    Topic::filter(Topic::title.eq(title)).exists(tx).await.unwrap()
}

fn message(result: &Result<TxTopic>) -> Option<String> {
    match result {
        Err(Error::Configuration(message)) => Some(message.clone()),
        _ => None,
    }
}

/// `topic.save` of a new topic whose `after_create` raises, inside the save's own transaction.
async fn create_in_savepoint(tx: &Transaction<'_>) -> Result<TxTopic> {
    tx.transaction::<_, _, Error>(async |sp| {
        TxTopic::new().title("A new topic").author_name("Ben").approved(true).create(sp).await
    })
    .await
}

#[tokio::test]
async fn transactions__test_callback_rollback_in_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_save: Some("Make the transaction rollback"),
        ..Plan::default()
    });
    // "Make sure the second save gets the after_create callback called": it fires on a retry.
    for _ in 0..2 {
        let created = create_in_savepoint(&tx).await;
        check_err("L733", &created);
        check("L734", &message(&created));
        // `!new_topic.persisted?` is still true: the row was rolled back with the callback.
        check("L735", &!stored(&tx, "A new topic").await);
        // `new_topic.id` is still nil: a failed create has no record to carry an id.
        check("L737", &created.as_ref().ok().map(|t| *t.id.get()));
    }
}

/// Rails' `create` swallows the callback's `RecordInvalid` and answers an unsaved record; the
/// typed `create` answers the `Err`. Either way nothing is stored and there is no id.
#[tokio::test]
async fn transactions__test_callback_rollback_in_create_with_record_invalid_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_create: Some(CreateRaise::Invalid),
        ..Plan::default()
    });
    let created = create_in_savepoint(&tx).await;
    check("L753", &stored(&tx, "A new topic").await);
    check("L754", &created.as_ref().ok().map(|t| *t.id.get()));
}

#[tokio::test]
async fn transactions__test_callback_rollback_in_create_with_rollback_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_create: Some(CreateRaise::Rollback),
        ..Plan::default()
    });
    let created = create_in_savepoint(&tx).await;
    check("L765", &stored(&tx, "A new topic").await);
    check("L766", &created.as_ref().ok().map(|t| *t.id.get()));
}

#[tokio::test]
async fn transactions__test_nested_transaction_with_new_transaction_applies_parent_state_on_rollback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx.transaction::<_, _, Error>(async |outer| {
        Topic::new().title("A new topic").create(outer).await?;
        outer
            .transaction::<_, _, Error>(async |inner| {
                Topic::new().title("Another new topic").create(inner).await?;
                check("L793", &stored(inner, "A new topic").await);
                check("L794", &stored(inner, "Another new topic").await);
                Ok(())
            })
            .await?;
        outer.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap_or(());
    check("L800", &!stored(&tx, "A new topic").await);
    check("L801", &!stored(&tx, "Another new topic").await);
}

#[tokio::test]
async fn transactions__test_nested_transaction_without_new_transaction_applies_parent_state_on_rollback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A nested block without `requires_new:` joins its parent: the same handle.
    tx.transaction::<_, _, Error>(async |outer| {
        Topic::new().title("A new topic").create(outer).await?;
        Topic::new().title("Another new topic").create(outer).await?;
        check("L814", &stored(outer, "A new topic").await);
        check("L815", &stored(outer, "Another new topic").await);
        outer.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap_or(());
    check("L821", &!stored(&tx, "A new topic").await);
    check("L822", &!stored(&tx, "Another new topic").await);
}

#[tokio::test]
async fn transactions__test_double_nested_transaction_applies_parent_state_on_rollback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx.transaction::<_, _, Error>(async |outer| {
        Topic::new().title("A new topic").create(outer).await?;
        Topic::new().title("Another new topic").create(outer).await?;
        Topic::new().title("Another new topic of course").create(outer).await?;
        check("L841", &stored(outer, "A new topic").await);
        check("L842", &stored(outer, "Another new topic").await);
        check("L843", &stored(outer, "Another new topic of course").await);
        outer.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap_or(());
    check("L848", &!stored(&tx, "A new topic").await);
    check("L849", &!stored(&tx, "Another new topic").await);
    check("L850", &!stored(&tx, "Another new topic of course").await);
}

/// `topic.destroy` inside a block that rolls back: the row is still there (`persisted?`).
#[tokio::test]
async fn transactions__test_rollback_for_freshly_persisted_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new().title("fresh").create(&tx).await.unwrap();
    tx.transaction::<_, _, Error>(async |sp| {
        topic.delete(sp).await?;
        sp.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap_or(());
    check("L1324", &stored(&tx, "fresh").await);
}
