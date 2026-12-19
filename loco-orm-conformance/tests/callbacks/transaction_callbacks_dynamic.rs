//! `transaction_callbacks_test.rb` `test_set_callback_with_on` (`spec-gap:12.16`, queue 205, D2521). Rails mutates
//! the class's callback chain at run time (`skip_callback`, `set_callback(.., on: :update)`); `Db::set_callback` /
//! `skip_callback` are that chain for a pool. The two named callbacks of `TopicWithCallbacksOnUpdate` are
//! registered on the pool the way the class body declares them (`after_commit :one, on: :update` then
//! `after_update_commit :two`), and the history is the class-level `history`.
use std::sync::{Arc, Mutex};

use loco_orm::{CallbackPhase, Op};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

type History = Arc<Mutex<Vec<&'static str>>>;

fn declare(db: &loco_orm::Db, name: &'static str, history: &History) {
    let history = history.clone();
    db.set_callback::<Topic>(
        CallbackPhase::AfterCommit,
        name,
        Some(Op::Update),
        move |_, _| {
            history.lock().unwrap().push(name);
        },
    );
}

fn seen(history: &History) -> Vec<Sym> {
    history
        .lock()
        .unwrap()
        .iter()
        .map(|n| Sym::new(n))
        .collect()
}

#[tokio::test]
async fn transaction_callbacks__test_set_callback_with_on() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let history: History = Arc::default();
    declare(db, "after_commit_on_update_1", &history);
    declare(db, "after_commit_on_update_2", &history);

    let topic = Topic::new()
        .set(Topic::title, "New topic")
        .create()
        .on(db)
        .await
        .unwrap();
    check("L1071", &seen(&history));

    topic
        .clone()
        .change()
        .set(Topic::title, "Updated topic 1")
        .update()
        .on(db)
        .await
        .unwrap();
    check("L1075", &seen(&history));

    db.skip_callback::<Topic>(CallbackPhase::AfterCommit, "after_commit_on_update_2");
    topic
        .change()
        .set(Topic::title, "Updated topic 2")
        .update()
        .on(db)
        .await
        .unwrap();
    check("L1080", &seen(&history));

    declare(db, "after_commit_on_update_2", &history);
    let topic = Topic::new()
        .set(Topic::title, "New topic")
        .create()
        .on(db)
        .await
        .unwrap();
    topic
        .change()
        .set(Topic::title, "Updated topic 3")
        .update()
        .on(db)
        .await
        .unwrap();
    check("L1087", &seen(&history));
}

// ---- the other 12.16 rows (D2521): a failed before_commit pops its transaction, and two records ----
// ---- that Rails cannot tell apart by `object_id` each hear their own commit / rollback ------------

use loco_orm::{Db, Error, Executor};
use loco_orm_conformance::ar::tx::{self, Act, Plan, TxTopic};
use loco_orm_conformance::fixtures::topics;

const FIXTURES: &[&str] = &["topics", "owners", "pets"];

#[tokio::test]
async fn transaction_callbacks__test_before_commit_exception_should_pop_transaction_stack() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = TxTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    tx::arm(Plan {
        raise_before_commit: Some("better pop this txn from the stack!"),
        ..Plan::default()
    });
    let saved = first.change().update().on(cx.db()).await;
    // The save fails and `current_transaction` is the connection's null transaction again: nothing is left open on
    // the pool. Rails records the transaction object (opaque), so the check is the comparison held.
    check_held(
        "L109",
        &["assert_equal"],
        saved.is_err() && !cx.db().__in_transaction(),
    );
    tx::arm(Plan::default());
}

/// Two new records saved in one block, then the block commits or rolls back: the history each one kept.
async fn two_records(db: &Db, commit: bool) -> (Vec<Sym>, Vec<Sym>) {
    let act = vec![(None, Act::Push)];
    tx::arm(if commit {
        Plan {
            commit: act,
            ..Plan::default()
        }
    } else {
        Plan {
            rollback: act,
            ..Plan::default()
        }
    });
    let (mut first, mut second) = (None, None);
    let block = db
        .transaction::<_, _, Error>(async |tx| {
            first = Some(*TxTopic::new().create().on(tx).await?.id.get());
            second = Some(*TxTopic::new().create().on(tx).await?.id.get());
            if !commit {
                tx.set_rollback_only();
            }
            Ok(())
        })
        .await;
    block.unwrap();
    let log = tx::take_log();
    tx::arm(Plan::default());
    let name = if commit {
        "after_commit"
    } else {
        "after_rollback"
    };
    let of = |id: Option<i64>| -> Vec<Sym> {
        log.iter()
            .filter(|seen| Some(**seen) == id)
            .map(|_| Sym::new(name))
            .collect()
    };
    (of(first), of(second))
}

#[tokio::test]
async fn transaction_callbacks__test_saving_two_records_that_override_object_id_should_run_after_commit_callbacks_for_both(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let (first, second) = two_records(cx.db(), true).await;
    check("L520", &first);
    check("L521", &second);
}

#[tokio::test]
async fn transaction_callbacks__test_saving_two_records_that_override_object_id_should_run_after_rollback_callbacks_for_both(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let (first, second) = two_records(cx.db(), false).await;
    check("L541", &first);
    check("L542", &second);
}
