//! `counter_cache_test.rb` (D165): `update_counters` / `increment_counter` / `decrement_counter` /
//! `reset_counters` are `Model::counters(keys)`, one builder (`add`, `reset`, `touch`,
//! `touch_columns`). `Topic.reset_counters(id, :replies)` is `.reset(Topic::replies)`; a has_many
//! names its count column with `counter_cache = col`, as Rails reads it from the child.
//! An unsaved `Car.new` with built engines is two typed creates: the car, then each engine.

use crate::common::gap;
use loco_orm_conformance::ar::assoc::i2::*;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :categories, :categorizations, :cars, :dogs, :dog_lovers, :people,
/// :friendships, :subscribers, :subscriptions, :books, :cpk_orders, :cpk_books`
/// (`counter_cache_test.rb:25`).
const FIXTURES: &[&str] = &[
    "topics",
    "categories",
    "categorizations",
    "cars",
    "dogs",
    "dog_lovers",
    "people",
    "friendships",
    "subscribers",
    "subscriptions",
    "books",
    "cpk_orders",
    "cpk_books",
];

/// `assert_difference [a, b], n`: both differences are `n`. A pair that differs is not a
/// difference at all (`i64::MIN`), so `check` fails.
fn both(a: i64, b: i64) -> i64 {
    if a == b {
        a
    } else {
        i64::MIN
    }
}

fn topic_id(id: i64) -> Id<Topic> {
    Id::new(id)
}

/// `Topic.find(id).reload.replies_count`.
async fn replies(id: i64, tx: &Transaction<'_>) -> i64 {
    i64::from(
        Topic::find(topic_id(id), tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0),
    )
}

async fn unique_replies(id: i64, tx: &Transaction<'_>) -> i64 {
    i64::from(
        Topic::find(topic_id(id), tx)
            .await
            .unwrap()
            .unique_replies_count
            .unwrap_or(0),
    )
}

/// `record.update_columns updated_at: 5.minutes.ago, written_on: 5.minutes.ago` (`assert_touching`):
/// the two timestamps it read back.
async fn backdate(tx: &Transaction<'_>) -> (NaiveDateTime, NaiveDateTime) {
    let then = (tx.now() - chrono::Duration::minutes(5)).naive_utc();
    Topic::query()
        .filter(Topic::id.eq(topic_id(1)))
        .change()
        .updated_at(then)
        .written_on(then)
        .update_all(tx)
        .await
        .unwrap();
    let topic = Topic::find(topic_id(1), tx).await.unwrap();
    (topic.updated_at.unwrap(), topic.written_on.unwrap())
}

/// The `assert_operator previous, :<, record.reload.attr` of `assert_touching`.
async fn touched(before: (NaiveDateTime, NaiveDateTime), written_on: bool, tx: &Transaction<'_>) {
    let topic = Topic::find(topic_id(1), tx).await.unwrap();
    check_instants(
        "L522",
        Instants::Before,
        before.0,
        topic.updated_at.unwrap(),
    );
    if written_on {
        check_instants(
            "L522",
            Instants::Before,
            before.1,
            topic.written_on.unwrap(),
        );
    }
}

#[tokio::test]
async fn counter_cache__test_increment_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    check("L42", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_increment_counter_by_specific_amount() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 2)
        .update(&tx)
        .await
        .unwrap();
    check("L48", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_increment_counter_for_cpk_model() {
    if gap("persistence-composite-key") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_increment_counter_for_multiple_cpk_model_records() {
    if gap("persistence-composite-key") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_decrement_counter_for_cpk_model() {
    if gap("persistence-composite-key") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_reset_counters_for_cpk_model() {
    if gap("persistence-composite-key") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_reset_counters_for_cpk_model_with_string_ids() {
    if gap("persistence-composite-key") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_update_counter_for_decrement_for_cpk_model() {
    if gap("persistence-composite-key") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_decrement_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .update(&tx)
        .await
        .unwrap();
    check("L68", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_decrement_counter_by_specific_amount() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -2)
        .update(&tx)
        .await
        .unwrap();
    check("L74", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_reset_counters() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // throw the count off by 1
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .update(&tx)
        .await
        .unwrap();
    check("L91", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_reset_counters_by_counter_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `:replies_count` names the counter of `has_many :replies`: the relation is the typed name.
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .update(&tx)
        .await
        .unwrap();
    check("L101", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_reset_counters_for_multiple_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Topic::counters([topic_id(1), topic_id(2)])
        .add(Topic::replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let before = (replies(1, &tx).await, replies(2, &tx).await);
    Topic::counters([topic_id(1), topic_id(2)])
        .reset(Topic::replies)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L110",
        &both(
            replies(1, &tx).await - before.0,
            replies(2, &tx).await - before.1,
        ),
    );
}

#[tokio::test]
async fn counter_cache__test_reset_multiple_counters() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .add(Topic::unique_replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let before = (replies(1, &tx).await, unique_replies(1, &tx).await);
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .update(&tx)
        .await
        .unwrap();
    check(
        "L117",
        &both(
            replies(1, &tx).await - before.0,
            unique_replies(1, &tx).await - before.1,
        ),
    );
}

/// `test_reset_counters_with_string_argument` and `_with_string_id`: `reset_counters(id, "replies")`
/// and `reset_counters(id.to_s, :replies)`: a relation is a typed item and a key is its key type, so
/// neither string form exists (`na(R17)`, the manifest rows).

#[tokio::test]
async fn counter_cache__test_reset_counters_with_modularized_and_camelized_classnames() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let special = SpecialTopic::new()
        .title("Special")
        .create(&tx)
        .await
        .unwrap();
    SpecialTopic::counters([special.id])
        .add(SpecialTopic::replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let count = |tx| async move {
        SpecialTopic::find(special.id, tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0)
    };
    let before = count(&tx).await;
    SpecialTopic::counters([special.id])
        .reset(SpecialTopic::special_replies)
        .update(&tx)
        .await
        .unwrap();
    check("L143", &i64::from(count(&tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_reset_counter_with_belongs_to_which_has_class_name() {
    if gap("counter-cache-morph") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_reset_the_right_counter_if_two_have_the_same_class_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david: Id<DogLover> = Id::new(1);
    let count = async |tx: &_, trained: bool| -> i64 {
        let row = DogLover::find(david, tx).await.unwrap();
        i64::from(
            if trained {
                row.trained_dogs_count
            } else {
                row.bred_dogs_count
            }
            .unwrap_or(0),
        )
    };
    DogLover::counters([david])
        .add(DogLover::bred_dogs_count, 1)
        .update(&tx)
        .await
        .unwrap();
    DogLover::counters([david])
        .add(DogLover::trained_dogs_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let before = count(&tx, false).await;
    DogLover::counters([david])
        .reset(DogLover::bred_dogs)
        .update(&tx)
        .await
        .unwrap();
    check("L164", &(count(&tx, false).await - before));
    let before = count(&tx, true).await;
    DogLover::counters([david])
        .reset(DogLover::trained_dogs)
        .update(&tx)
        .await
        .unwrap();
    check("L167", &(count(&tx, true).await - before));
}

#[tokio::test]
async fn counter_cache__test_reset_counter_skips_query_for_correct_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .update(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(
        Topic::counters([topic_id(1)])
            .reset(Topic::replies)
            .update(&tx),
    )
    .await;
    check("L177", &(i64::try_from(sql.statements.len()).unwrap()));
}

#[tokio::test]
async fn counter_cache__test_reset_counter_performs_query_for_correct_counter_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .update(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(
        Topic::counters([topic_id(1)])
            .reset(Topic::replies)
            .touch()
            .update(&tx),
    )
    .await;
    check("L187", &(i64::try_from(sql.statements.len()).unwrap()));
}

#[tokio::test]
async fn counter_cache__test_update_counter_with_initial_null_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general: Id<Category> = Id::new(1);
    let category = Category::find(general, &tx).await.unwrap();
    let n = category
        .related(Category::categorizations)
        .count(&tx)
        .await
        .unwrap();
    check("L218", &n);
    check("L219", &category.categorizations_count);
    Category::counters([general])
        .add(Category::categorizations_count, n)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L222",
        &Category::find(general, &tx)
            .await
            .unwrap()
            .categorizations_count,
    );
}

#[tokio::test]
async fn counter_cache__test_update_counter_for_decrement() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -3)
        .update(&tx)
        .await
        .unwrap();
    check("L226", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_update_counters_of_multiple_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = (replies(1, &tx).await, replies(2, &tx).await);
    Topic::counters([topic_id(1), topic_id(2)])
        .add(Topic::replies_count, 2)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L234",
        &both(
            replies(1, &tx).await - before.0,
            replies(2, &tx).await - before.1,
        ),
    );
}

#[tokio::test]
async fn counter_cache__test_update_multiple_counters() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = (replies(1, &tx).await, unique_replies(1, &tx).await);
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 2)
        .add(Topic::unique_replies_count, 2)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L240",
        &both(
            replies(1, &tx).await - before.0,
            unique_replies(1, &tx).await - before.1,
        ),
    );
}

#[tokio::test]
async fn counter_cache__test_update_other_counters_on_parent_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = DogLover::find(Id::new(1), &tx).await.unwrap();
    let joanna: Id<DogLover> = Id::new(2);
    let before = DogLover::find(joanna, &tx)
        .await
        .unwrap()
        .dogs_count
        .unwrap_or(0);
    david.delete(&tx).await.unwrap();
    let after = DogLover::find(joanna, &tx)
        .await
        .unwrap()
        .dogs_count
        .unwrap_or(0);
    check("L256", &i64::from(after - before));
}

#[tokio::test]
async fn counter_cache__test_reset_the_right_counter_if_two_have_the_same_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let done = Person::counters([Id::<Person>::new(1)])
        .reset(Person::friends_too)
        .update(&tx)
        .await;
    check("L263", &done.is_ok());
}

#[tokio::test]
async fn counter_cache__test_reset_counter_of_has_many_through_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let webster = "webster132".to_owned();
    Subscriber::counters([webster.clone()])
        .reset(Subscriber::books)
        .update(&tx)
        .await
        .unwrap();
    Subscriber::counters([webster.clone()])
        .add(Subscriber::books_count, 1)
        .update(&tx)
        .await
        .unwrap();
    let count = async |tx: &_| {
        i64::from(
            Subscriber::find(webster.clone(), tx)
                .await
                .unwrap()
                .books_count,
        )
    };
    let before = count(&tx).await;
    Subscriber::counters([webster.clone()])
        .reset(Subscriber::books)
        .update(&tx)
        .await
        .unwrap();
    check("L273", &(count(&tx).await - before));
}

// `test_the_passed_symbol_needs_to_be_an_association_name_or_counter_name` is the compile-fail row
// `tests/ui/associations__counter_cache__test_the_passed_symbol_needs_to_be_an_association_name_or_counter_name.rs`.

#[tokio::test]
async fn counter_cache__test_reset_counter_works_with_select_declared_on_association() {
    if gap("partial-select") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_counters_are_updated_both_in_memory_and_in_the_database_on_create() {
    // `car.engines_count` in memory is 2 after `save!`; a row is an immutable value, so there is
    // no in-memory counter to read.
    if gap("counter-cache-in-memory") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_counter_caches_are_updated_in_memory_when_the_default_value_is_nil() {
    // `car.engines_count` in memory is 2 after `save!`; a row is an immutable value, so there is
    // no in-memory counter to read.
    if gap("counter-cache-in-memory") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_update_counters_in_a_polymorphic_relationship() {
    if gap("counter-cache-morph") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_removing_association_updates_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael: Id<Person> = Id::new(1);
    let before = Person::find(michael, &tx)
        .await
        .unwrap()
        .cars_count
        .unwrap_or(0);
    Car::find(Id::new(1), &tx)
        .await
        .unwrap()
        .delete(&tx)
        .await
        .unwrap();
    let after = Person::find(michael, &tx)
        .await
        .unwrap()
        .cars_count
        .unwrap_or(0);
    check("L328", &i64::from(after - before));
}

#[tokio::test]
async fn counter_cache__test_update_counters_doesn_t_touch_timestamps_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (updated, _) = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .update(&tx)
        .await
        .unwrap();
    check_instants(
        "L339",
        Instants::Equal,
        updated,
        Topic::find(topic_id(1), &tx)
            .await
            .unwrap()
            .updated_at
            .unwrap(),
    );
}

#[tokio::test]
async fn counter_cache__test_update_counters_doesn_t_touch_timestamps_with_touch() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `touch: []` touches nothing: no `touch` call.
    let (updated, _) = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .update(&tx)
        .await
        .unwrap();
    check_instants(
        "L348",
        Instants::Equal,
        updated,
        Topic::find(topic_id(1), &tx)
            .await
            .unwrap()
            .updated_at
            .unwrap(),
    );
}

#[tokio::test]
async fn counter_cache__test_update_counters_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .touch()
        .update(&tx)
        .await
        .unwrap();
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_update_counters_with_touch_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_update_counters_with_touch_i_updated_at_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_update_multiple_counters_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 2)
        .add(Topic::unique_replies_count, 2)
        .touch()
        .update(&tx)
        .await
        .unwrap();
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_update_multiple_counters_with_touch_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 2)
        .add(Topic::unique_replies_count, 2)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_update_multiple_counters_with_touch_i_updated_at_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 2)
        .add(Topic::unique_replies_count, 2)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_reset_counters_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .touch()
        .update(&tx)
        .await
        .unwrap();
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_reset_counters_with_touch_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_reset_counters_with_touch_i_updated_at_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_reset_multiple_counters_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .add(Topic::unique_replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .touch()
        .update(&tx)
        .await
        .unwrap();
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_reset_multiple_counters_with_touch_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .add(Topic::unique_replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_reset_multiple_counters_with_touch_i_updated_at_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .add(Topic::unique_replies_count, 1)
        .update(&tx)
        .await
        .unwrap();
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_increment_counters_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .touch()
        .update(&tx)
        .await
        .unwrap();
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_increment_counters_with_touch_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_increment_counters_with_touch_i_updated_at_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, 1)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_decrement_counters_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .touch()
        .update(&tx)
        .await
        .unwrap();
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_decrement_counters_with_touch_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_decrement_counters_with_touch_i_updated_at_written_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .touch_columns(Topic::written_on)
        .update(&tx)
        .await
        .unwrap();
    touched(before, true, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_update_counters_of_multiple_records_with_touch_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = backdate(&tx).await;
    let counts = (replies(1, &tx).await, replies(2, &tx).await);
    Topic::counters([topic_id(1), topic_id(2)])
        .add(Topic::replies_count, 2)
        .touch()
        .update(&tx)
        .await
        .unwrap();
    check(
        "L361",
        &both(
            replies(1, &tx).await - counts.0,
            replies(2, &tx).await - counts.1,
        ),
    );
    touched(before, false, &tx).await;
}

#[tokio::test]
async fn counter_cache__test_counter_cache_column() {
    if gap("counter-cache-reflection") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_inactive_counter_cache() {
    if gap("counter-cache-size") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn counter_cache__test_active_counter_cache() {
    if gap("counter-cache-size") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}
