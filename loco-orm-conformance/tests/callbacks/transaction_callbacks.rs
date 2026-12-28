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

use declared::{ActionAndCondition, MultipleActions, OnDestroy, OnUpdate, SavedTopic, GONE, RACE};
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

/// Models whose callbacks are declared as the test's classes declare them, with `history` as [`take`](declared::take).
mod declared {
    use loco_orm::write::dirty::Saved;
    use loco_orm_conformance::mig::Sym;
    use loco_orm_conformance::prelude::*;
    use std::future::{Future, IntoFuture};
    use std::pin::Pin;
    use std::sync::{Mutex, PoisonError};

    static HISTORY: Mutex<Vec<Sym>> = Mutex::new(Vec::new());

    fn note(event: &str) {
        let mut history = HISTORY.lock().unwrap_or_else(PoisonError::into_inner);
        history.push(Sym::new(event));
    }

    /// `history`, emptied.
    pub fn take() -> Vec<Sym> {
        std::mem::take(&mut *HISTORY.lock().unwrap_or_else(PoisonError::into_inner))
    }

    const SAVE: &[Op] = &[Op::Create, Op::Update];

    /// `TopicWithCallbacks` with `after_commit_block(:save)`.
    #[model(table_name = "topics", callbacks)]
    pub struct SavedTopic {
        pub id: Id<SavedTopic>,
        pub title: Option<String>,
    }

    impl Callbacks for SavedTopic {
        fn callbacks(chain: &mut Chain<Self>) {
            chain.after_commit_on(SAVE, |_, _| note("after_save"));
        }
    }

    /// `TopicWithCallbacksOnMultipleActions` (`transaction_callbacks_test.rb:593`).
    #[model(table_name = "topics", callbacks)]
    pub struct MultipleActions {
        pub id: Id<MultipleActions>,
        #[column(default)]
        pub approved: Option<bool>,
        /// `attr_accessor :save_before_commit_history`.
        #[transient]
        pub save_before_commit_history: bool,
    }

    impl Callbacks for MultipleActions {
        fn callbacks(chain: &mut Chain<Self>) {
            chain
                .after_commit_on(&[Op::Create, Op::Delete], |_, _| note("create_and_destroy"))
                .after_commit_on(SAVE, |_, _| note("create_and_update"))
                .after_commit_on(&[Op::Update, Op::Delete], |_, _| note("update_and_destroy"))
                .before_commit(|topic, _| {
                    if topic.save_before_commit_history {
                        note("before_commit");
                    }
                });
        }
    }

    /// `TopicWithCallbacksOnActionAndCondition` (`transaction_callbacks_test.rb:862`).
    #[model(table_name = "topics", callbacks)]
    pub struct ActionAndCondition {
        pub id: Id<ActionAndCondition>,
        #[column(default)]
        pub approved: Option<bool>,
    }

    impl ActionAndCondition {
        fn run_callback(&self) -> bool {
            note("run_callback?");
            *self.id.get() > 0
        }
    }

    impl Callbacks for ActionAndCondition {
        fn callbacks(chain: &mut Chain<Self>) {
            chain.after_commit_on(SAVE, |topic, _| {
                if topic.run_callback() {
                    note("create_or_update");
                }
            });
        }
    }

    /// `TopicWithCallbacksOnDestroy` (`transaction_callbacks_test.rb:757`).
    #[model(table_name = "topics", callbacks)]
    pub struct OnDestroy {
        pub id: Id<OnDestroy>,
        pub author_name: Option<String>,
    }

    /// What `before_destroy_for_transaction` of the next record does: it writes the author of the clone, if
    /// there is one to write, and destroys the clone.
    #[derive(Default)]
    pub struct Race {
        pub clone: Option<(OnDestroy, Option<&'static str>)>,
        pub updated: Option<Saved<OnDestroy>>,
    }

    pub static RACE: Mutex<Race> = Mutex::new(Race {
        clone: None,
        updated: None,
    });

    type Written<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

    impl Callbacks for OnDestroy {
        fn callbacks(chain: &mut Chain<Self>) {
            chain.after_commit_on(&[Op::Delete], |_, _| note("commit_on_destroy"));
            chain.after_rollback_on(&[Op::Delete], |_, _| note("rollback_on_destroy"));
        }

        async fn before_destroy_in<E: loco_orm::Primary>(&self, _db: &E) -> Result<()> {
            let next = RACE.lock().unwrap().clone.take();
            let Some((mut clone, author)) = next else {
                return Ok(());
            };
            if let Some(author) = author {
                let change = clone.change().set(Self::author_name, author);
                let update: Written<'_, _> = Box::pin(change.update_saved().into_future());
                let saved = update.await?;
                clone = saved.clone();
                RACE.lock().unwrap().updated = Some(saved);
            }
            let destroy: Written<'_, _> = Box::pin(clone.destroy().into_future());
            destroy.await.map(drop)
        }
    }

    /// `TopicWithCallbacksOnUpdate` (`transaction_callbacks_test.rb:767`).
    #[model(table_name = "topics", callbacks)]
    pub struct OnUpdate {
        pub id: Id<OnUpdate>,
        pub author_name: Option<String>,
    }

    /// The record `before_save_for_transaction` destroys.
    pub static GONE: Mutex<Option<OnUpdate>> = Mutex::new(None);

    impl Callbacks for OnUpdate {
        fn callbacks(chain: &mut Chain<Self>) {
            chain.after_commit_on(&[Op::Update], |_, _| note("commit_on_update"));
        }

        async fn before_save_in<E: loco_orm::Primary>(
            _draft: &mut Draft<'_, Self>,
            _op: Op,
            _db: &E,
        ) -> Result<()> {
            let gone = GONE.lock().unwrap().take();
            if let Some(topic) = gone {
                topic.destroy().await?;
            }
            Ok(())
        }
    }
}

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
    drop(declared::take());
    let record = SavedTopic::new()
        .set(SavedTopic::title, "New topic")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `record.history` keeps every event.
    let mut history = declared::take();
    check("L172", &history);
    record
        .change()
        .set(SavedTopic::title, "Another topic")
        .update()
        .on(cx.db())
        .await
        .unwrap();
    history.extend(declared::take());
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
    let db = cx.db();
    // Active Record's own tests run the callbacks in the old order, the last declared first.
    db.set_run_after_transaction_callbacks_in_order_defined(false);
    drop(declared::take());
    let topic = MultipleActions::new().create().on(db).await.unwrap();
    check("L617", &declared::take());
    let approved = topic.change().set(MultipleActions::approved, true);
    let topic = approved.update().on(db).await.unwrap();
    check("L622", &declared::take());
    topic.destroy().on(db).await.unwrap();
    check("L626", &declared::take());
}

#[tokio::test]
async fn transaction_callbacks__test_trigger_once_on_multiple_deletion_within_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = OnDestroy::new().create().on(cx.db()).await.unwrap();
    let clone = OnDestroy::find(topic.id).on(cx.db()).await.unwrap();
    RACE.lock().unwrap().clone = Some((clone, None));
    drop(declared::take());
    // The clone's destroy meets the one that is running, which takes the row.
    topic.destroy().on(cx.db()).await.unwrap();
    check("L788", &declared::take());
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
    let topic = OnUpdate::new().create().on(cx.db()).await.unwrap();
    let clone = OnUpdate::find(topic.id).on(cx.db()).await.unwrap();
    *GONE.lock().unwrap() = Some(topic);
    drop(declared::take());
    let author = clone.change().set(OnUpdate::author_name, "Test Author");
    // The update finds no row, which it reports as an error where Rails' `save` is silent.
    match author.update().on(cx.db()).await {
        Err(Error::NotFound { .. }) => {}
        other => panic!("a row that is gone was updated: {other:?}"),
    }
    check("L855", &declared::take());
}

#[tokio::test]
async fn transaction_callbacks__test_callback_on_action_with_condition() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    drop(declared::take());
    let topic = ActionAndCondition::new().create().on(db).await.unwrap();
    check("L886", &declared::take());
    let approved = topic.change().set(ActionAndCondition::approved, true);
    let topic = approved.update().on(db).await.unwrap();
    check("L891", &declared::take());
    topic.destroy().on(db).await.unwrap();
    check("L895", &declared::take());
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
    // `add_transaction_execution_blocks`: of the blocks for each end and action, only one ran.
    check("L274", &on_ops(&take_events()));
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
    check("L296", &on_ops(&take_events()));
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
    check("L308", &on_ops(&take_events()));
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
    let db = cx.db();
    db.set_run_after_transaction_callbacks_in_order_defined(false);
    drop(declared::take());
    let topic = MultipleActions::new().set(MultipleActions::save_before_commit_history, true);
    topic.create().on(db).await.unwrap();
    check("L634", &declared::take());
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
    let topic = OnDestroy::new().create().on(cx.db()).await.unwrap();
    let clone = OnDestroy::find(topic.id).on(cx.db()).await.unwrap();
    RACE.lock().unwrap().clone = Some((clone.clone(), Some("Test Author Clone")));
    drop(declared::take());
    let mut updated = None;
    rolled_back(&cx, async |tx| {
        let author = topic
            .clone()
            .change()
            .set(OnDestroy::author_name, "Test Author");
        let saved = author.update_saved().on(tx).await?;
        saved.clone().destroy().on(tx).await?;
        updated = Some(saved);
        Ok(())
    })
    .await;
    // `destroyed?`: a record does not learn of the rollback, so the table is asked (D6282).
    let destroyed = async |id| OnDestroy::find(id).on(cx.db()).await.is_err();
    check("L834", &!destroyed(topic.id).await);
    check("L835", &!destroyed(clone.id).await);
    // What each write changed is to be saved again.
    let topic = updated.unwrap().rolled_back(topic);
    check("L836", &topic.attribute_change(OnDestroy::author_name));
    let clone_updated = RACE.lock().unwrap().updated.take();
    let clone = clone_updated.unwrap().rolled_back(clone);
    check("L837", &clone.attribute_change(OnDestroy::author_name));
    check("L839", &declared::take());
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
    // `assert_predicate topic, :persisted?`: a record does not say so itself (D6282). The hook ran, its update
    // failed validation, and the committed row is there with its title.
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
    // The records are values, whose ids nothing takes back: L402 and L403 can say no more than L396 and
    // L398, and L404 that the rows are there.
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
    // `assert_nil first.id`: a record is a value and does not learn of the rollback (D5103), so its id is not
    // checked; what is: no row has it.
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
