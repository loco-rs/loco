//! `transaction_callbacks_test.rb`.
//!
//! These rows need a commit that really happens, so each runs on `Cx::isolated`: its own
//! database on PostgreSQL (the shared one rolls back). Rails runs them inside the fixture
//! transaction and fires the callbacks when its savepoint is released; here `after_commit`
//! runs when the outermost transaction commits, which on `cx.db()` is the write's own
//! (D87). The models are `ar::TopicWithCallbacks` and friends: a hook is a function of the
//! row, so Rails' per-instance `history` is `ar::take_events()`, and an `on:` filter is the
//! op the hook receives. `content = "abort"` stands in for `abort_before_update`,
//! `abort_before_destroy` and a `valid?` that returns false.
//!
//! Not ported, with the reason: the rows that register callbacks on a particular instance
//! and expect only that instance to hear them (`..._for_new_record_if_create_succeeds_
//! creating_through_association`, `..._and_doesnt_leaky`), the savepoint rows with
//! per-instance counters, and the `TopicWithTitleHistory` rows, which expect Rails to run the
//! commit callbacks once per instance rather than once per write. `touch` runs the commit
//! callbacks and `after_touch`, and `before_commit` exists (unit A3, D127): the ports of those
//! are at the end of the file, on `ar::assoc::a3`'s chain models.

use loco_orm_conformance::ar::{
    take_events, PersonWithCallbacks, TopicOnActionAndCondition, TopicOnDestroyOrUpdate,
    TopicOnMultipleActions, TopicWithCallbacks,
};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :owners, :pets` (`transaction_callbacks_test.rb:7`).
const FIXTURES: &[&str] = &["topics", "owners", "pets"];

/// `add_transaction_execution_blocks`: the history of an `on:` callback, as Rails names it.
fn on_ops(events: &[String]) -> Vec<Sym> {
    events
        .iter()
        .filter_map(|e| e.split_once(':'))
        .map(|(kind, op)| Sym::new(&format!("{kind}_on_{op}")))
        .collect()
}

/// A callback without `on:` (`after_commit_block { :after_commit }`).
fn plain(events: &[String]) -> Vec<Sym> {
    events
        .iter()
        .filter_map(|e| e.split_once(':'))
        .map(|(kind, _)| Sym::new(&format!("after_{kind}")))
        .collect()
}

/// The events of one action, named as the Rails test names them.
fn only(events: &[String], wanted: &str, name: &str) -> Vec<Sym> {
    events
        .iter()
        .filter(|e| *e == wanted)
        .map(|_| Sym::new(name))
        .collect()
}

async fn first(db: &Db) -> TopicWithCallbacks {
    TopicWithCallbacks::find(Id::new(topics::FIRST), db)
        .await
        .unwrap()
}

#[tokio::test]
async fn transaction_callbacks__test_call_after_commit_after_transaction_commits() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    // `@first.save!` with nothing changed still writes as far as callbacks go.
    first.change().update(cx.db()).await.unwrap();
    check("L118", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_any_callbacks_after_transaction_commits_for_invalid_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    // `def @first.valid?(*) = false`: a halted write.
    let saved = first.change().content("abort").update(cx.db()).await;
    check("L129", &saved.is_ok());
    check("L130", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_any_callbacks_after_explicit_transaction_commits_for_invalid_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    let tx = cx.db().begin().await.unwrap();
    let saved = first.change().content("abort").update(&tx).await;
    tx.commit().await.unwrap();
    check("L142", &saved.is_ok());
    check("L144", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_after_commit_on_update_based_on_previous_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    let first = first.change().update(cx.db()).await.unwrap();
    // The blocks are added after the first save, so what it fired is not history.
    take_events();
    // `@first.abort_before_update = true; @first.transaction { @first.save }`.
    let tx = cx.db().begin().await.unwrap();
    let _halted = first.change().content("abort").update(&tx).await;
    tx.commit().await.unwrap();
    check("L154", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_after_commit_on_destroy_based_on_previous_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    first.clone().delete(cx.db()).await.unwrap();
    take_events();
    // The record is gone; destroying it again does nothing and fires nothing (Rails also
    // sets `abort_before_destroy`, which a deleted row cannot show).
    let tx = cx.db().begin().await.unwrap();
    let _again = first.delete(&tx).await;
    tx.commit().await.unwrap();
    check("L164", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_save_after_transaction_commits_for_saving_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let record = TopicWithCallbacks::new()
        .title("New topic")
        .create(cx.db())
        .await
        .unwrap();
    // `after_commit_block(:save)`: `after_save_commit` is create and update.
    let saves = |events: &[String]| {
        events
            .iter()
            .filter(|e| *e == "commit:create" || *e == "commit:update")
            .map(|_| Sym::new("after_save"))
            .collect::<Vec<_>>()
    };
    check("L172", &saves(&take_events()));
    record
        .change()
        .title("Another topic")
        .update(cx.db())
        .await
        .unwrap();
    // Rails' history is cumulative; the first save's event is still in it.
    let mut history = vec![Sym::new("after_save")];
    history.extend(saves(&take_events()));
    check("L175", &history);
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_update_after_transaction_commits_for_existing_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    first.change().update(cx.db()).await.unwrap();
    check("L182", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_destroy_after_transaction_commits_for_destroyed_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    first.delete(cx.db()).await.unwrap();
    check("L189", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_create_after_transaction_commits_for_new_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    TopicWithCallbacks::new()
        .title("New topic")
        .create(cx.db())
        .await
        .unwrap();
    check("L197", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_top_level_transactions() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    check("L243", &plain(&take_events()));
    // `@first.touch` in the Rails test: a write in a nested block (`touch` runs no hooks).
    let mut inside = Vec::new();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            tx.transaction(async |nested| first.change().update(nested).await)
                .await?;
            inside = plain(&take_events());
            Ok(())
        })
        .await
        .unwrap();
    check("L249", &inside);
    check("L251", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_callbacks_with_optimistic_locking() {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let person = PersonWithCallbacks::new()
        .first_name("first name")
        .create(cx.db())
        .await
        .unwrap();
    let person = person
        .change()
        .first_name("another name")
        .update(cx.db())
        .await
        .unwrap();
    person.delete(cx.db()).await.unwrap();
    check("L586", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_on_multiple_actions() {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let topic = TopicOnMultipleActions::new().create(cx.db()).await.unwrap();
    let names = |events: Vec<String>| events.into_iter().map(|e| Sym::new(&e)).collect::<Vec<_>>();
    check("L617", &names(take_events()));
    let topic = topic.change().approved(true).update(cx.db()).await.unwrap();
    check("L622", &names(take_events()));
    topic.delete(cx.db()).await.unwrap();
    check("L626", &names(take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_trigger_once_on_multiple_deletion_within_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicOnDestroyOrUpdate::new().create(cx.db()).await.unwrap();
    let clone = TopicOnDestroyOrUpdate::find(topic.id, cx.db())
        .await
        .unwrap();
    take_events();
    // `before_destroy_for_transaction { topic_clone.destroy }`: a second record deletes the
    // same row inside the transaction of the first delete.
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let inner = clone.delete(tx).await;
            let outer = topic.delete(tx).await;
            Ok((inner.is_ok(), outer.is_ok()))
        })
        .await
        .unwrap();
    check(
        "L788",
        &only(&take_events(), "commit:destroy", "commit_on_destroy"),
    );
}

#[tokio::test]
async fn transaction_callbacks__test_trigger_once_on_multiple_deletions() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicOnDestroyOrUpdate::new().create(cx.db()).await.unwrap();
    let clone = TopicOnDestroyOrUpdate::find(topic.id, cx.db())
        .await
        .unwrap();
    take_events();
    topic.clone().delete(cx.db()).await.unwrap();
    // The second and third deletes find nothing to delete and fire nothing.
    let _second = topic.delete(cx.db()).await;
    let _third = clone.delete(cx.db()).await;
    check(
        "L801",
        &only(&take_events(), "commit:destroy", "commit_on_destroy"),
    );
}

#[tokio::test]
async fn transaction_callbacks__test_trigger_on_update_where_row_was_deleted() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicOnDestroyOrUpdate::new().create(cx.db()).await.unwrap();
    let clone = TopicOnDestroyOrUpdate::find(topic.id, cx.db())
        .await
        .unwrap();
    take_events();
    topic.delete(cx.db()).await.unwrap();
    // `topic_clone.save` finds the row gone: the update matches nothing.
    let _gone = clone
        .change()
        .author_name("Test Author")
        .update(cx.db())
        .await;
    check(
        "L855",
        &only(&take_events(), "commit:update", "commit_on_update"),
    );
}

#[tokio::test]
async fn transaction_callbacks__test_callback_on_action_with_condition() {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let names = |events: Vec<String>| events.into_iter().map(|e| Sym::new(&e)).collect::<Vec<_>>();
    let topic = TopicOnActionAndCondition::new()
        .create(cx.db())
        .await
        .unwrap();
    check("L886", &names(take_events()));
    let topic = topic.change().approved(true).update(cx.db()).await.unwrap();
    check("L891", &names(take_events()));
    topic.delete(cx.db()).await.unwrap();
    check("L895", &names(take_events()));
}

// ---- `CallbackOrderTest` (unit A3, D127) -------------------------------------------------------
//
// `before_commit`, `after_commit(prepend: true)`, `after_save_commit` and
// `run_after_transaction_callbacks_in_order_defined` are the typed chain's (`ar::assoc::a3`).

use loco_orm_conformance::ar::assoc::a3::{take_order, OrderedTopic, ReversedTopic};

macro_rules! callback_order {
    ($name:ident, $model:ident, $lines:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::isolated(&[]).await;
            let db = cx.db();
            take_order();
            let topic = $model::new().create(db).await.unwrap();
            check($lines[0], &take_order());

            let topic = topic.change().approved(true).update(db).await.unwrap();
            check($lines[1], &take_order());

            db.transaction::<_, _, loco_orm::Error>(async |tx| {
                topic.clone().change().approved(false).update(tx).await?;
                tx.set_rollback_only();
                Ok(())
            })
            .await
            .unwrap();
            let topic = $model::query().first(db).await.unwrap().unwrap();
            check($lines[2], &take_order());

            topic.delete(db).await.unwrap();
            check($lines[3], &take_order());
        }
    };
}

callback_order!(
    transaction_callbacks__test_callbacks_run_in_order_defined_in_model_if_using_run_after_transaction_callbacks_in_order_defined,
    OrderedTopic,
    ["L698", "L703", "L711", "L715"]
);
callback_order!(
    transaction_callbacks__test_callbacks_run_in_reverse_order_defined_in_model_if_not_using_run_after_transaction_callbacks_in_order_defined,
    ReversedTopic,
    ["L721", "L726", "L734", "L738"]
);

// ---- touch runs the commit callbacks (unit A3, D127) ------------------------------------------

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_update_after_transaction_commits_for_existing_record_on_touch(
) {
    let cx = Cx::isolated(FIXTURES).await;
    use loco_orm_conformance::ar::assoc::a3::{take_log, TouchedTopic};
    // `add_transaction_execution_blocks @first`: the model's own `after_commit(on: ..)` callbacks.
    let first = TouchedTopic::find(Id::new(topics::FIRST), cx.db())
        .await
        .unwrap();
    take_log();
    first.touch(cx.db()).await.unwrap();
    check("L238", &take_log());
}

#[tokio::test]
async fn transaction_callbacks__test_saving_a_record_with_a_belongs_to_that_specifies_touching_the_parent_should_call_callbacks_on_the_parent_object(
) {
    use loco_orm_conformance::ar::assoc::a3::{TouchingPet, OWNER_COMMITTED};
    use std::sync::atomic::Ordering;
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let pet = TouchingPet::query().first(db).await.unwrap().unwrap();
    OWNER_COMMITTED.store(false, Ordering::SeqCst);
    pet.change()
        .name("Fluffy the Third")
        .update(db)
        .await
        .unwrap();
    check("L501", &OWNER_COMMITTED.load(Ordering::SeqCst));
}

/// `skip_callback` / `set_callback` at run time rewrite the class's callback list; a chain is
/// built once from `Callbacks::callbacks` and never changes (`callback-chain-mutation`).
#[tokio::test]
async fn transaction_callbacks__test_set_callback_with_on() {
    if known_gap(OracleDialect::Sqlite, "callback-chain-mutation")
        || known_gap(OracleDialect::Postgres, "callback-chain-mutation")
    {
        return;
    }
    unreachable!("no run-time callback mutation");
}

// ---- rollback callbacks (unit D2, D163) ---------------------------------------------------------
//
// Rails' `Topic.transaction { @first.save!; raise ActiveRecord::Rollback }` is a transaction
// block that ends with `set_rollback_only()`.

use loco_orm_conformance::ar::assoc::d2::{count_of, take_rows, D2Topic};

/// Run `body` in a transaction on the isolated database that rolls back.
async fn rolled_back<F>(cx: &Cx, body: F)
where
    F: AsyncFnOnce(&loco_orm::Transaction<'_>) -> loco_orm::Result<()>,
{
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            body(tx).await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_callbacks__test_call_after_rollback_after_transaction_rollsback() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    rolled_back(&cx, async |tx| first.change().update(tx).await.map(|_| ())).await;
    check("L263", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_update_after_transaction_rollsback_for_existing_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    rolled_back(&cx, async |tx| first.change().update(tx).await.map(|_| ())).await;
    // `add_transaction_execution_blocks`: only the `on: :update` rollback block ran.
    let rollbacks: Vec<String> = take_events()
        .into_iter()
        .filter(|e| e.starts_with("rollback"))
        .collect();
    check("L274", &on_ops(&rollbacks));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_update_after_transaction_rollsback_for_existing_record_on_touch(
) {
    use loco_orm_conformance::ar::assoc::a3::{take_log, TouchedTopic};
    let cx = Cx::isolated(FIXTURES).await;
    let first = TouchedTopic::find(Id::new(topics::FIRST), cx.db())
        .await
        .unwrap();
    take_log();
    rolled_back(&cx, async |tx| first.touch(tx).await.map(|_| ())).await;
    check("L285", &take_log());
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_destroy_after_transaction_rollsback_for_destroyed_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    rolled_back(&cx, async |tx| first.delete(tx).await.map(|_| ())).await;
    let rollbacks: Vec<String> = take_events()
        .into_iter()
        .filter(|e| e.starts_with("rollback"))
        .collect();
    check("L296", &on_ops(&rollbacks));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_create_after_transaction_rollsback_for_new_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    rolled_back(&cx, async |tx| {
        TopicWithCallbacks::new()
            .title("New topic")
            .create(tx)
            .await
            .map(|_| ())
    })
    .await;
    let rollbacks: Vec<String> = take_events()
        .into_iter()
        .filter(|e| e.starts_with("rollback"))
        .collect();
    check("L308", &on_ops(&rollbacks));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_records_rolled_back_to_a_savepoint(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = D2Topic::find(Id::new(topics::FIRST), cx.db())
        .await
        .unwrap();
    let second = D2Topic::find(Id::new(3), cx.db()).await.unwrap();
    let (first_id, second_id) = (*first.id.get(), *second.id.get());
    take_rows();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            first.change().update(tx).await?;
            tx.transaction::<_, _, loco_orm::Error>(async |inner| {
                second.change().update(inner).await?;
                inner.set_rollback_only();
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    let rows = take_rows();
    check("L349", &count_of(&rows, first_id, "commit"));
    check("L350", &count_of(&rows, first_id, "rollback"));
    check("L351", &count_of(&rows, second_id, "commit"));
    check("L352", &count_of(&rows, second_id, "rollback"));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_records_rolled_back_to_a_savepoint_when_release_savepoint_fails(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = D2Topic::find(Id::new(topics::FIRST), cx.db())
        .await
        .unwrap();
    let id = *first.id.get();
    take_rows();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            first.clone().change().update(tx).await?;
            for _ in 0..2 {
                tx.transaction::<_, _, loco_orm::Error>(async |inner| {
                    first.clone().change().update(inner).await?;
                    inner.set_rollback_only();
                    Ok(())
                })
                .await?;
            }
            Ok(())
        })
        .await
        .unwrap();
    let rows = take_rows();
    check("L374", &count_of(&rows, id, "commit"));
    check("L375", &count_of(&rows, id, "rollback"));
}

// ---- before_commit and a rolled-back delete (unit D2, D163) ------------------------------------

use loco_orm_conformance::ar::assoc::d2::{take_names, D2Destroy, D2Multi};

#[tokio::test]
async fn transaction_callbacks__test_before_commit_actions() {
    let cx = Cx::isolated(FIXTURES).await;
    take_names();
    D2Multi::new().create(cx.db()).await.unwrap();
    let names: Vec<Sym> = take_names().iter().map(|n| Sym::new(n)).collect();
    check("L634", &names);
}

#[tokio::test]
async fn transaction_callbacks__test_rollback_on_multiple_deletions() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = D2Destroy::new().create(cx.db()).await.unwrap();
    let clone = D2Destroy::find(topic.id, cx.db()).await.unwrap();
    take_names();
    // `before_destroy_for_transaction`: the clone updates and destroys itself first.
    rolled_back(&cx, async |tx| {
        topic
            .clone()
            .change()
            .author_name("Test Author")
            .update(tx)
            .await?;
        clone
            .clone()
            .change()
            .author_name("Test Author Clone")
            .update(tx)
            .await?;
        clone.clone().delete(tx).await?;
        let _gone = topic.clone().delete(tx).await;
        Ok(())
    })
    .await;
    // Neither record is destroyed once the transaction is undone, and each still has the
    // change it was about to save.
    let (topic, clone) = (
        D2Destroy::find(topic.id, cx.db()).await,
        D2Destroy::find(clone.id, cx.db()).await,
    );
    check("L834", &topic.is_ok());
    check("L835", &clone.is_ok());
    let pending = |record: D2Destroy, name: &str| {
        record
            .change()
            .author_name(name)
            .attribute_change(D2Destroy::author_name)
    };
    check("L836", &pending(topic.unwrap(), "Test Author"));
    check("L837", &pending(clone.unwrap(), "Test Author Clone"));
    let names: Vec<Sym> = take_names().iter().map(|n| Sym::new(n)).collect();
    check("L839", &names);
}

// ---- known gaps (unit D2, D163) ----------------------------------------------------------------

/// `after_commit` / `before_commit` are `fn(&M, Op)`: a callback has no handle to write with
/// (`commit-callback-writes`).
macro_rules! commit_callback_writes {
    ($name:ident) => {
        #[tokio::test]
        async fn $name() {
            if known_gap(OracleDialect::Sqlite, "commit-callback-writes")
                || known_gap(OracleDialect::Postgres, "commit-callback-writes")
            {
                return;
            }
            unreachable!("a commit callback cannot write");
        }
    };
}

commit_callback_writes!(
    transaction_callbacks__test_save_in_after_create_commit_wont_invoke_extra_after_create_commit
);
commit_callback_writes!(transaction_callbacks__test_before_commit_update_in_same_transaction);

/// One callback per record per transaction, run on the last instance saved
/// (`after-commit-dedupe`).
macro_rules! after_commit_dedupe {
    ($name:ident) => {
        #[tokio::test]
        async fn $name() {
            if known_gap(OracleDialect::Sqlite, "after-commit-dedupe")
                || known_gap(OracleDialect::Postgres, "after-commit-dedupe")
            {
                return;
            }
            unreachable!("commit callbacks run once per write");
        }
    };
}

after_commit_dedupe!(transaction_callbacks__test_created_callback_called_on_last_to_save_of_separate_instances_in_a_transaction);
after_commit_dedupe!(transaction_callbacks__test_updated_callback_called_on_last_to_save_of_separate_instances_in_a_transaction);

/// Commit and rollback callbacks cannot fail (`fn(&M, Op)`): a callback that raises, and the
/// state a raise leaves behind, are not expressible (`commit-callback-writes`).
macro_rules! fallible_callbacks {
    ($($name:ident),*) => {$(
        #[tokio::test]
        async fn $name() {
            if known_gap(OracleDialect::Sqlite, "commit-callback-writes")
                || known_gap(OracleDialect::Postgres, "commit-callback-writes")
            {
                return;
            }
            unreachable!("a commit callback cannot fail");
        }
    )*};
}

fallible_callbacks!(
    transaction_callbacks__test_before_commit_exception_should_pop_transaction_stack,
    transaction_callbacks__test_after_commit_callback_should_not_swallow_errors,
    transaction_callbacks__test_after_commit_callback_when_raise_should_not_restore_state,
    transaction_callbacks__test_after_rollback_callback_should_not_swallow_errors_when_set_to_raise,
    transaction_callbacks__test_after_rollback_callback_when_raise_should_restore_state,
    transaction_callbacks__test_after_commit_chain_not_called_on_errors
);
