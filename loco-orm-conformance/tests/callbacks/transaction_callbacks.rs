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
//! Three rows are compile-fail probes (the two `should_validate_on_condition` rows and the destroy of a
//! new record) and one is exempt (`after_commit_does_not_mutate_the_if_options_array`). `touch` runs the
//! commit callbacks and `after_touch`, and `before_commit` exists (unit A3, D127): the ports of those
//! are at the end of the file, on `ar::assoc::a3`'s chain models.

use loco_orm::write::tracked::Tracked;
use loco_orm_conformance::ar::{
    take_events, PersonWithCallbacks, TopicOnActionAndCondition, TopicOnDestroyOrUpdate,
    TopicOnMultipleActions, TopicWithCallbacks,
};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :owners, :pets` (`transaction_callbacks_test.rb:7`).
const FIXTURES: &[&str] = &["topics", "owners", "pets"];

/// `TopicWithCallbacks` for the rows that need a validation or a `touch`: `after_commit_block { :after_commit }`,
/// `after_rollback_block { :after_rollback }`, and a rule that a topic without a title breaks.
mod plain_blocks {
    use loco_orm_conformance::mig::Sym;
    use loco_orm_conformance::prelude::*;

    static HISTORY: std::sync::Mutex<Vec<Sym>> = std::sync::Mutex::new(Vec::new());

    fn note(event: &str) {
        HISTORY.lock().unwrap().push(Sym::new(event));
    }

    /// `@first.history`, emptied.
    pub fn take_history() -> Vec<Sym> {
        std::mem::take(&mut *HISTORY.lock().unwrap())
    }

    #[model(table_name = "topics", callbacks)]
    pub struct BlockTopic {
        pub id: Id<BlockTopic>,
        #[column(max_len = 250)]
        #[validate(presence)]
        pub title: Option<String>,
        #[timestamp(updated)]
        pub updated_at: Option<NaiveDateTime>,
    }

    impl Callbacks for BlockTopic {
        fn callbacks(chain: &mut Chain<Self>) {
            chain.after_commit(|_, _| note("after_commit"));
            chain.after_rollback(|_, _| note("after_rollback"));
        }
    }
}
use plain_blocks::{take_history as take_blocks, BlockTopic};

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
    TopicWithCallbacks::find(Id::new(topics::FIRST))
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn transaction_callbacks__test_call_after_commit_after_transaction_commits() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    // `@first.save!` with nothing changed still writes as far as callbacks go.
    first.change().update().on(cx.db()).await.unwrap();
    check("L118", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_any_callbacks_after_transaction_commits_for_invalid_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = BlockTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    drop(take_blocks());
    // `def @first.valid?(*) = false`: the record breaks a rule.
    let saved = first
        .change()
        .set(BlockTopic::title, None)
        .update()
        .on(cx.db())
        .await;
    check("L129", &!matches!(saved, Err(Error::Validation(_))));
    check("L130", &take_blocks());
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_any_callbacks_after_explicit_transaction_commits_for_invalid_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = BlockTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    drop(take_blocks());
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            let saved = first
                .change()
                .set(BlockTopic::title, None)
                .update()
                .on(tx)
                .await;
            check("L142", &!matches!(saved, Err(Error::Validation(_))));
            Ok(())
        })
        .await
        .unwrap();
    check("L144", &take_blocks());
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_after_commit_on_update_based_on_previous_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    let first = first.change().update().on(cx.db()).await.unwrap();
    // The blocks are added after the first save, so what it fired is not history.
    take_events();
    // `@first.abort_before_update = true; @first.transaction { @first.save }`.
    let tx = cx.db().begin().await.unwrap();
    let _halted = first
        .change()
        .set(TopicWithCallbacks::content, "abort")
        .update()
        .on(&tx)
        .await;
    tx.commit().await.unwrap();
    check("L154", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_dont_call_after_commit_on_destroy_based_on_previous_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let mut first = first(cx.db()).await;
    first.clone().destroy().on(cx.db()).await.unwrap();
    take_events();
    // `@first.abort_before_destroy = true; @first.transaction { @first.destroy }`.
    first.content = Some("abort".to_owned());
    let tx = cx.db().begin().await.unwrap();
    let _again = first.destroy().on(&tx).await;
    tx.commit().await.unwrap();
    check("L164", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_save_after_transaction_commits_for_saving_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let record = TopicWithCallbacks::new()
        .set(TopicWithCallbacks::title, "New topic")
        .create()
        .on(cx.db())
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
        .set(TopicWithCallbacks::title, "Another topic")
        .update()
        .on(cx.db())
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
    first.change().update().on(cx.db()).await.unwrap();
    check("L182", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_destroy_after_transaction_commits_for_destroyed_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    first.destroy().on(cx.db()).await.unwrap();
    check("L189", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_create_after_transaction_commits_for_new_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    TopicWithCallbacks::new()
        .set(TopicWithCallbacks::title, "New topic")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L197", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_top_level_transactions() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = BlockTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    drop(take_blocks());
    check("L243", &take_blocks());
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.transaction::<_, _, Error>(async |nested| first.touch().on(nested).await)
                .await?;
            check("L249", &take_blocks());
            Ok(())
        })
        .await
        .unwrap();
    check("L251", &take_blocks());
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_callbacks_with_optimistic_locking() {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let person = PersonWithCallbacks::new()
        .set(PersonWithCallbacks::first_name, "first name")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let person = person
        .change()
        .set(PersonWithCallbacks::first_name, "another name")
        .update()
        .on(cx.db())
        .await
        .unwrap();
    person.destroy().on(cx.db()).await.unwrap();
    check("L586", &on_ops(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_on_multiple_actions() {
    let cx = Cx::isolated(FIXTURES).await;
    take_events();
    let topic = TopicOnMultipleActions::new()
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let names = |events: Vec<String>| events.into_iter().map(|e| Sym::new(&e)).collect::<Vec<_>>();
    check("L617", &names(take_events()));
    let topic = topic
        .change()
        .set(TopicOnMultipleActions::approved, true)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    check("L622", &names(take_events()));
    topic.destroy().on(cx.db()).await.unwrap();
    check("L626", &names(take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_trigger_once_on_multiple_deletion_within_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicOnDestroyOrUpdate::new()
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let clone = TopicOnDestroyOrUpdate::find(topic.id)
        .on(cx.db())
        .await
        .unwrap();
    take_events();
    // `before_destroy_for_transaction { topic_clone.destroy }`: a second record deletes the
    // same row inside the transaction of the first delete.
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let inner = clone.destroy().on(tx).await;
            let outer = topic.destroy().on(tx).await;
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
    let topic = TopicOnDestroyOrUpdate::new()
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let clone = TopicOnDestroyOrUpdate::find(topic.id)
        .on(cx.db())
        .await
        .unwrap();
    take_events();
    topic.clone().destroy().on(cx.db()).await.unwrap();
    // The second and third deletes find nothing to delete and fire nothing.
    let _second = topic.destroy().on(cx.db()).await;
    let _third = clone.destroy().on(cx.db()).await;
    check(
        "L801",
        &only(&take_events(), "commit:destroy", "commit_on_destroy"),
    );
}

#[tokio::test]
async fn transaction_callbacks__test_trigger_on_update_where_row_was_deleted() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicOnDestroyOrUpdate::new()
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let clone = TopicOnDestroyOrUpdate::find(topic.id)
        .on(cx.db())
        .await
        .unwrap();
    take_events();
    // `before_save_for_transaction { topic.destroy }`: the row goes inside the transaction of the clone's save,
    // whose update then matches nothing.
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            topic.destroy().on(tx).await?;
            let _gone = clone
                .change()
                .set(TopicOnDestroyOrUpdate::author_name, "Test Author")
                .update()
                .on(tx)
                .await;
            Ok(())
        })
        .await
        .unwrap();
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
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L886", &names(take_events()));
    let topic = topic
        .change()
        .set(TopicOnActionAndCondition::approved, true)
        .update()
        .on(cx.db())
        .await
        .unwrap();
    check("L891", &names(take_events()));
    topic.destroy().on(cx.db()).await.unwrap();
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
            let topic = $model::new().create().on(db).await.unwrap();
            check($lines[0], &take_order());

            let topic = topic
                .change()
                .set($model::approved, true)
                .update()
                .on(db)
                .await
                .unwrap();
            check($lines[1], &take_order());

            db.transaction::<_, _, loco_orm::Error>(async |tx| {
                topic
                    .clone()
                    .change()
                    .set($model::approved, false)
                    .update()
                    .on(tx)
                    .await?;
                tx.set_rollback_only();
                Ok(())
            })
            .await
            .unwrap();
            let topic = $model::query().first().on(db).await.unwrap().unwrap();
            check($lines[2], &take_order());

            topic.destroy().on(db).await.unwrap();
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
    let first = TouchedTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    take_log();
    first.touch().on(cx.db()).await.unwrap();
    check("L238", &take_log());
}

#[tokio::test]
async fn transaction_callbacks__test_saving_a_record_with_a_belongs_to_that_specifies_touching_the_parent_should_call_callbacks_on_the_parent_object(
) {
    use loco_orm_conformance::ar::assoc::a3::{TouchingPet, OWNER_COMMITTED};
    use std::sync::atomic::Ordering;
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let pet = TouchingPet::query().first().on(db).await.unwrap().unwrap();
    OWNER_COMMITTED.store(false, Ordering::SeqCst);
    pet.change()
        .set(TouchingPet::name, "Fluffy the Third")
        .update()
        .on(db)
        .await
        .unwrap();
    check("L501", &OWNER_COMMITTED.load(Ordering::SeqCst));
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
    rolled_back(&cx, async |tx| {
        first.change().update().on(tx).await.map(|_| ())
    })
    .await;
    check("L263", &plain(&take_events()));
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_update_after_transaction_rollsback_for_existing_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    rolled_back(&cx, async |tx| {
        first.change().update().on(tx).await.map(|_| ())
    })
    .await;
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
    let first = TouchedTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    take_log();
    rolled_back(&cx, async |tx| first.touch().on(tx).await.map(|_| ())).await;
    check("L285", &take_log());
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_rollback_on_destroy_after_transaction_rollsback_for_destroyed_record(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = first(cx.db()).await;
    take_events();
    rolled_back(&cx, async |tx| first.destroy().on(tx).await).await;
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
            .set(TopicWithCallbacks::title, "New topic")
            .create()
            .on(tx)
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
    let first = D2Topic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    let second = D2Topic::find(Id::new(3)).on(cx.db()).await.unwrap();
    let (first_id, second_id) = (*first.id.get(), *second.id.get());
    take_rows();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            first.change().update().on(tx).await?;
            tx.transaction::<_, _, loco_orm::Error>(async |inner| {
                second.change().update().on(inner).await?;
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
    let first = D2Topic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    let id = *first.id.get();
    take_rows();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            first.clone().change().update().on(tx).await?;
            for _ in 0..2 {
                tx.transaction::<_, _, loco_orm::Error>(async |inner| {
                    first.clone().change().update().on(inner).await?;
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
    D2Multi::new().create().on(cx.db()).await.unwrap();
    let names: Vec<Sym> = take_names().iter().map(|n| Sym::new(n)).collect();
    check("L634", &names);
}

/// `record.update!(author_name: name)` on a record edited in place: the edit is written, and stays
/// pending until the transaction is known to have committed (`changes_applied`).
async fn update_author(
    record: &mut Tracked<D2Destroy>,
    name: &str,
    tx: &loco_orm::Transaction<'_>,
) -> loco_orm::Result<()> {
    record.set(D2Destroy::author_name, name);
    let author = record.author_name.clone();
    let row = record.original().clone();
    row.change()
        .set(D2Destroy::author_name, author)
        .update()
        .on(tx)
        .await
        .map(drop)
}

/// `topic.destroy; topic.destroy` in one transaction. The second destroy finds no row and says so
/// (`NotFound`, D188) where Rails answers the record; the block goes on, commits, and the commit
/// callback runs once.
#[tokio::test]
async fn transaction_callbacks__test_trigger_once_on_multiple_deletions_in_a_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    take_names();
    let topic = D2Destroy::new().create().on(cx.db()).await.unwrap();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            topic.clone().destroy().on(tx).await?;
            match topic.destroy().on(tx).await {
                Err(loco_orm::Error::NotFound { .. }) => Ok(()),
                other => panic!("the second destroy answered {other:?}"),
            }
        })
        .await
        .unwrap();
    let names: Vec<Sym> = take_names().iter().map(|n| Sym::new(n)).collect();
    check("L814", &names);
}

#[tokio::test]
async fn transaction_callbacks__test_rollback_on_multiple_deletions() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = D2Destroy::new().create().on(cx.db()).await.unwrap();
    let clone = D2Destroy::find(topic.id).on(cx.db()).await.unwrap();
    let (mut topic, mut clone) = (Tracked::new(topic), Tracked::new(clone));
    take_names();
    rolled_back(&cx, async |tx| {
        update_author(&mut topic, "Test Author", tx).await?;
        // `before_destroy_for_transaction`: the clone updates and destroys itself first.
        update_author(&mut clone, "Test Author Clone", tx).await?;
        clone.original().clone().destroy().on(tx).await?;
        match topic.original().clone().destroy().on(tx).await {
            Err(loco_orm::Error::NotFound { .. }) => Ok(()),
            other => panic!("the second destroy answered {other:?}"),
        }
    })
    .await;
    // Neither record is destroyed once the transaction is undone, and each still has the
    // change it was about to save.
    check(
        "L834",
        &topic.original().clone().reload().on(cx.db()).await.is_ok(),
    );
    check(
        "L835",
        &clone.original().clone().reload().on(cx.db()).await.is_ok(),
    );
    check("L836", &topic.attribute_change(D2Destroy::author_name));
    check("L837", &clone.attribute_change(D2Destroy::author_name));
    let names: Vec<Sym> = take_names().iter().map(|n| Sym::new(n)).collect();
    check("L839", &names);
}

// ---- known gaps (unit D2, D163) ----------------------------------------------------------------

// `after_commit_in` / `before_commit_in` (D395) hand the commit callback an executor: the
// pool after the `COMMIT`, the committing transaction before it. A hook is a function of the
// row, so Rails' per-instance `after_commit_block` is the model's own hook, guarded by `op`
// as Rails guards with `on:`.
use loco_orm_conformance::ar::be::{
    take_commits, take_valid_outcomes, BeBeforeCommitTopic, BeCommitTopic, BeValidTopic,
};

/// `after_create_commit { save! }` does not run the create callback again.
#[tokio::test]
async fn transaction_callbacks__test_save_in_after_create_commit_wont_invoke_extra_after_create_commit(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let _ = take_commits();
    BeCommitTopic::new().create().on(cx.db()).await.unwrap();
    let history: Vec<Sym> = take_commits().iter().map(|n| Sym::new(n)).collect();
    check("L221", &history);
}

/// A failed `update` inside `after_commit` does not take the committed create back.
#[tokio::test]
async fn transaction_callbacks__test_after_commit_callback_should_not_rollback_state_that_already_been_succeeded(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let _ = take_valid_outcomes();
    let first = BeValidTopic::new()
        .set(BeValidTopic::title, "foo")
        .create()
        .on(db)
        .await
        .unwrap();
    // The hook ran, its update failed validation, and the committed row keeps its title.
    let outcomes = take_valid_outcomes();
    let stored = BeValidTopic::find(first.id).on(db).await;
    let kept = stored
        .as_ref()
        .is_ok_and(|t| t.title.as_deref() == Some("foo"));
    check("L428", &(kept && outcomes == ["validation"]));
    check_held("L429", &["refute_nil"], *first.id.get() > 0);
    stored.unwrap().destroy().on(db).await.unwrap();
}

/// `before_commit { update(title: ..) }` writes in the committing transaction. The hook works on
/// its own copy of the row, so the record `create` returns keeps the title it had (L642).
#[tokio::test]
async fn transaction_callbacks__test_before_commit_update_in_same_transaction() {
    if known_gap(OracleDialect::Sqlite, "before-commit-record-in-hand")
        || known_gap(OracleDialect::Postgres, "before-commit-record-in-hand")
    {
        return;
    }
    let cx = Cx::isolated(FIXTURES).await;
    let topic = BeBeforeCommitTopic::new()
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L642", &topic.title);
    check("L643", &topic.reload().on(cx.db()).await.unwrap().title);
}

/// One callback per row per transaction, run for the last instance saved
/// (`after-commit-dedupe`).
use loco_orm_conformance::ar::tx::{take_history, TopicWithTitleHistory};

#[tokio::test]
async fn transaction_callbacks__test_created_callback_called_on_last_to_save_of_separate_instances_in_a_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let topic = TopicWithTitleHistory::new()
                .set(TopicWithTitleHistory::title, "A")
                .create()
                .on(tx)
                .await?;
            let again = TopicWithTitleHistory::find(*topic.id.get()).on(tx).await?;
            again
                .change()
                .set(TopicWithTitleHistory::title, "B")
                .update()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L925", &take_history());
}

#[tokio::test]
async fn transaction_callbacks__test_updated_callback_called_on_last_to_save_of_separate_instances_in_a_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicWithTitleHistory::new()
        .set(TopicWithTitleHistory::title, "one")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let id = *topic.id.get();
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .change()
                .set(TopicWithTitleHistory::title, "two")
                .update()
                .on(tx)
                .await?;
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .change()
                .set(TopicWithTitleHistory::title, "three")
                .update()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L952", &take_history());
}

#[tokio::test]
async fn transaction_callbacks__test_destroyed_callback_called_on_destroyed_instance_when_preceded_in_transaction_by_save_from_separate_instance(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicWithTitleHistory::new()
        .set(TopicWithTitleHistory::title, "one")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let id = *topic.id.get();
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .change()
                .set(TopicWithTitleHistory::title, "two")
                .update()
                .on(tx)
                .await?;
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .destroy()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L980", &take_history());
}

#[tokio::test]
async fn transaction_callbacks__test_destroyed_callbacks_called_on_destroyed_instance_even_when_followed_by_update_from_separate_instances_in_a_transaction(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicWithTitleHistory::new()
        .set(TopicWithTitleHistory::title, "one")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            TopicWithTitleHistory::find(*topic.id.get())
                .on(tx)
                .await?
                .destroy()
                .on(tx)
                .await?;
            // the stale instance updates a row that is gone: no rows, and no error in Rails
            topic
                .change()
                .set(TopicWithTitleHistory::title, "two")
                .update()
                .on(tx)
                .await
                .ok();
            Ok(())
        })
        .await
        .unwrap();
    check("L1008", &take_history());
}

// ---- `run_commit_callbacks_on_first_saved_instances_in_transaction = true` (deprecated, still shipped) ----
//
// The commit callbacks of a row saved from several instances in one transaction run for the
// first instance, with the operation it had (D3103).

#[tokio::test]
async fn transaction_callbacks__test_created_callback_called_on_first_to_save_in_transaction_with_old_configuration(
) {
    let cx = Cx::isolated(FIXTURES).await;
    cx.db()
        .set_run_commit_callbacks_on_first_saved_instances_in_transaction(true);
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let topic = TopicWithTitleHistory::new()
                .set(TopicWithTitleHistory::title, "A")
                .create()
                .on(tx)
                .await?;
            let again = TopicWithTitleHistory::find(*topic.id.get()).on(tx).await?;
            again
                .change()
                .set(TopicWithTitleHistory::title, "B")
                .update()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L938", &take_history());
}

#[tokio::test]
async fn transaction_callbacks__test_updated_callback_called_on_first_to_save_in_transaction_with_old_configuration(
) {
    let cx = Cx::isolated(FIXTURES).await;
    cx.db()
        .set_run_commit_callbacks_on_first_saved_instances_in_transaction(true);
    let topic = TopicWithTitleHistory::new()
        .set(TopicWithTitleHistory::title, "one")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let id = *topic.id.get();
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .change()
                .set(TopicWithTitleHistory::title, "two")
                .update()
                .on(tx)
                .await?;
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .change()
                .set(TopicWithTitleHistory::title, "three")
                .update()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L966", &take_history());
}

#[tokio::test]
async fn transaction_callbacks__test_updated_callback_called_on_first_to_save_when_followed_in_transaction_by_destroy_from_separate_instance_with_old_configuration(
) {
    let cx = Cx::isolated(FIXTURES).await;
    cx.db()
        .set_run_commit_callbacks_on_first_saved_instances_in_transaction(true);
    let topic = TopicWithTitleHistory::new()
        .set(TopicWithTitleHistory::title, "one")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let id = *topic.id.get();
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .change()
                .set(TopicWithTitleHistory::title, "two")
                .update()
                .on(tx)
                .await?;
            TopicWithTitleHistory::find(id)
                .on(tx)
                .await?
                .destroy()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L994", &take_history());
}

#[tokio::test]
async fn transaction_callbacks__test_destroyed_callbacks_called_on_first_saved_instance_in_transaction_with_old_configuration(
) {
    let cx = Cx::isolated(FIXTURES).await;
    cx.db()
        .set_run_commit_callbacks_on_first_saved_instances_in_transaction(true);
    let topic = TopicWithTitleHistory::new()
        .set(TopicWithTitleHistory::title, "one")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let _ = take_history();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            TopicWithTitleHistory::find(*topic.id.get())
                .on(tx)
                .await?
                .destroy()
                .on(tx)
                .await?;
            // the stale instance updates a row that is gone: no rows, and no error in Rails
            topic
                .change()
                .set(TopicWithTitleHistory::title, "two")
                .update()
                .on(tx)
                .await
                .ok();
            Ok(())
        })
        .await
        .unwrap();
    check("L1022", &take_history());
}

// ---- raising commit and rollback callbacks (unit TX, D192) -----------------------------------
//
// `Chain::try_before_commit` / `try_after_commit` / `try_after_rollback` register callbacks that
// may raise. The per-instance blocks of Rails (`@first.after_commit_block { fail "boom" }`) are
// the plan `ar::tx::arm` sets for this test's thread; `who` is the record's id.

use loco_orm_conformance::ar::tx::{self, Act, Plan, TxReply, TxTopic};

async fn hooked_first(db: &Db) -> TxTopic {
    TxTopic::find(Id::new(topics::FIRST)).on(db).await.unwrap()
}

#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_create_after_transaction_commits_for_new_record_if_create_succeeds_creating_through_association(
) {
    let cx = Cx::isolated(FIXTURES).await;
    drop(tx::take_events());
    let topic = TxTopic::new()
        .set(TxTopic::title, "New topic")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `topic.replies.create` has no content: the reply is invalid and nothing commits.
    let reply = topic
        .assoc(TxTopic::replies)
        .build(TxReply::new())
        .create()
        .on(cx.db())
        .await;
    match reply {
        Err(Error::Validation(_)) => {}
        other => panic!("a reply without content is invalid: {other:?}"),
    }
    check("L204", &tx::take_events());
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_callback_should_not_swallow_errors() {
    let cx = Cx::isolated(FIXTURES).await;
    let first = hooked_first(cx.db()).await;
    tx::arm(Plan {
        commit: vec![(Some(topics::FIRST), Act::Raise("boom"))],
        ..Plan::default()
    });
    // `Topic.transaction { @first.save! }`: the commit callback's error is the block's.
    let block = cx
        .db()
        .transaction::<_, _, Error>(async |tx| first.change().update().on(tx).await)
        .await;
    check_err("L380", &block);
}

/// `first.save!; second.save!` of two new records inside one block, returning their ids as
/// the block saw them (`assert_not_nil first.id`).
async fn save_two_new(db: &Db, rollback: bool) -> (Option<i64>, Option<i64>, Result<(), Error>) {
    let (mut first, mut second) = (None, None);
    let block = db
        .transaction::<_, _, Error>(async |tx| {
            first = Some(*TxTopic::new().create().on(tx).await?.id.get());
            second = Some(*TxTopic::new().create().on(tx).await?.id.get());
            if rollback {
                tx.set_rollback_only();
            }
            Ok(())
        })
        .await;
    (first, second, block)
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_callback_when_raise_should_not_restore_state() {
    let cx = Cx::isolated(FIXTURES).await;
    tx::arm(Plan {
        commit: vec![(None, Act::Raise("boom"))],
        ..Plan::default()
    });
    let (first, second, block) = save_two_new(cx.db(), false).await;
    // The raise comes after the commit: both records stay saved, and keep their ids.
    check_held("L396", &["refute_nil"], first.is_some());
    check_held("L398", &["refute_nil"], second.is_some());
    match block {
        Err(Error::Configuration(_)) => {}
        other => panic!("the commit callback's raise is the block's error: {other:?}"),
    }
    check_held("L402", &["refute_nil"], first.is_some());
    check_held("L403", &["refute_nil"], second.is_some());
    tx::arm(Plan::default());
    let reloaded = TxTopic::find(Id::new(first.unwrap()))
        .on(cx.db())
        .await
        .unwrap();
    check("L404", &reloaded);
}

#[tokio::test]
async fn transaction_callbacks__test_after_rollback_callback_should_not_swallow_errors_when_set_to_raise(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let first = hooked_first(cx.db()).await;
    tx::arm(Plan {
        rollback: vec![(Some(topics::FIRST), Act::Raise("error_class"))],
        ..Plan::default()
    });
    let block = cx
        .db()
        .transaction::<_, _, Error>(async |tx| {
            first.change().update().on(tx).await?;
            // `raise ActiveRecord::Rollback`
            tx.set_rollback_only();
            Ok(())
        })
        .await;
    check_err("L410", &block);
}

#[tokio::test]
async fn transaction_callbacks__test_after_rollback_callback_when_raise_should_restore_state() {
    let cx = Cx::isolated(FIXTURES).await;
    tx::arm(Plan {
        rollback: vec![(None, Act::Raise("error_class"))],
        ..Plan::default()
    });
    let (first, second, block) = save_two_new(cx.db(), true).await;
    check_held("L446", &["refute_nil"], first.is_some());
    check_held("L448", &["refute_nil"], second.is_some());
    match block {
        Err(Error::Configuration(_)) => {}
        other => panic!("the rollback callback's error ends the block: {other:?}"),
    }
    tx::arm(Plan::default());
    // `assert_nil first.id`: a record is a value and keeps no state to restore, so the
    // rolled-back save is observed as the row that is not there.
    let db = cx.db();
    let gone = async |id: Option<i64>| {
        TxTopic::query()
            .filter(TxTopic::id.eq(Id::new(id.unwrap())))
            .first()
            .on(db)
            .await
            .unwrap()
            .map(|t| *t.id.get())
    };
    check("L453", &gone(first).await);
    check("L454", &gone(second).await);
}

#[tokio::test]
async fn transaction_callbacks__test_after_commit_chain_not_called_on_errors() {
    let cx = Cx::isolated(FIXTURES).await;
    let make = async || TxTopic::new().create().on(cx.db()).await.unwrap();
    let (record_1, record_2, record_3) = (make().await, make().await, make().await);
    tx::arm(Plan {
        commit: vec![
            (Some(*record_1.id.get()), Act::Raise("raise")),
            (Some(*record_2.id.get()), Act::Push),
            (Some(*record_3.id.get()), Act::Push),
        ],
        ..Plan::default()
    });
    let block = cx
        .db()
        .transaction::<_, _, Error>(async |tx| {
            record_1.clone().change().update().on(tx).await?;
            record_2.clone().change().update().on(tx).await?;
            record_3.clone().change().update().on(tx).await?;
            Ok(())
        })
        .await;
    // `rescue # From record_1.after_commit`
    match block {
        Err(Error::Configuration(message)) if message == "raise" => {}
        other => panic!("record_1's after_commit raises: {other:?}"),
    }
    check("L486", &tx::take_log());
    // Control: with record_1 not raising, the same transaction runs the other two callbacks,
    // so the empty log above is the raise stopping the chain and not callbacks that never run.
    tx::arm(Plan {
        commit: vec![
            (Some(*record_2.id.get()), Act::Push),
            (Some(*record_3.id.get()), Act::Push),
        ],
        ..Plan::default()
    });
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            record_1.clone().change().update().on(tx).await?;
            record_2.clone().change().update().on(tx).await?;
            record_3.clone().change().update().on(tx).await?;
            Ok(())
        })
        .await
        .unwrap();
    let control = tx::take_log();
    if control != [*record_2.id.get(), *record_3.id.get()] {
        panic!("the control run recorded {control:?}");
    }
}

// ---- `..._and_doesnt_leaky` (unit AG, D392) ---------------------------------------------------

/// `ReplyWithCallbacks.new(content: "foo")` with `save_on_after_create`: the create's own
/// `after_create` saves the record again, then two more `save!` follow. The `on: :create` commit
/// callback ran once. The history counts only when the hook did save.
#[tokio::test]
async fn transaction_callbacks__test_only_call_after_commit_on_create_and_doesnt_leaky() {
    let cx = Cx::isolated(FIXTURES).await;
    drop(tx::take_events());
    tx::save_replies_on_create(true);
    let reply = TxReply::new()
        .set(TxReply::content, "foo")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let reply = reply
        .change()
        .set(TxReply::content, "bar")
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let reply = reply.change().update().on(cx.db()).await.unwrap();
    drop(reply);
    let events = tx::take_events();
    let saves = tx::save_replies_on_create(false);
    let history: Option<Vec<Sym>> =
        (saves == 1).then(|| events.into_iter().map(Sym::new).collect());
    check("L231", &history);
}

/// `tx.commit` raises: the write was not committed, so `after_rollback` runs and `after_commit`
/// does not (`transaction_callbacks_test.rb:311`). Rails stubs `tx.commit`; here the `COMMIT`
/// itself fails, on a deferred foreign key that only it reports.
#[tokio::test]
async fn transaction_callbacks__test_call_after_rollback_when_commit_fails() {
    use loco_orm_conformance::ar::assoc::ea::{EaFcChild, FC_HISTORY};
    let cx = Cx::isolated(FIXTURES).await;
    for sql in [
        "DROP TABLE IF EXISTS ea_fc_children",
        "DROP TABLE IF EXISTS ea_fc_parents",
        "CREATE TABLE ea_fc_parents (id INTEGER PRIMARY KEY)",
        "CREATE TABLE ea_fc_children (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL \
         REFERENCES ea_fc_parents(id) DEFERRABLE INITIALLY DEFERRED)",
    ] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    FC_HISTORY.lock().unwrap().clear();
    let mut saved = false;
    let committed = cx
        .db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            EaFcChild::new()
                .set(EaFcChild::id, Id::new(1))
                .set(EaFcChild::parent_id, 99)
                .create()
                .on(tx)
                .await?;
            saved = true;
            Ok(())
        })
        .await;
    // The save itself went through: the error is the `COMMIT`'s.
    check_held("L315", &["assert_raises"], saved && committed.is_err());
    let history: Vec<Sym> = FC_HISTORY
        .lock()
        .unwrap()
        .iter()
        .map(|e| Sym::new(e))
        .collect();
    check("L326", &history);
    for sql in ["DROP TABLE ea_fc_children", "DROP TABLE ea_fc_parents"] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
}
