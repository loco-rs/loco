//! `counter_cache_test.rb` (D165): `update_counters` / `increment_counter` / `decrement_counter` /
//! `reset_counters` are `Model::counters(keys)`, one builder (`add`, `reset`, `touch`,
//! `touch_columns`). `Topic.reset_counters(id, :replies)` is `.reset(Topic::replies)`; a has_many
//! names its count column with `counter_cache = col`, as Rails reads it from the child.
//! An unsaved `Car.new` with built engines is one `Graph`: the car, then each engine.

use loco_orm_conformance::ar::assoc::ck::CkOrder;
use loco_orm_conformance::ar::assoc::i2::*;
use loco_orm_conformance::ar::cd::{
    CdAircraft, CdBulb, CdCar, CdEngine, CdWheel, CdWheelWheelable,
};
use loco_orm_conformance::ar::cr::CrOrder;
use loco_orm_conformance::oracle::{known_gap, Dialect};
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
const fn both(a: i64, b: i64) -> i64 {
    if a == b {
        a
    } else {
        i64::MIN
    }
}

const fn topic_id(id: i64) -> Id<Topic> {
    Id::new(id)
}

/// `Cpk::Order.first(n)`: the first `n` orders by the composite key `(shop_id, id)`.
async fn first_orders(n: u64, tx: &Transaction<'_>) -> Vec<CkOrder> {
    CkOrder::query()
        .order(CkOrder::shop_id.asc())
        .order(CkOrder::id.asc())
        .first_n(n)
        .on(tx)
        .await
        .unwrap()
}

/// `order.reload.books_count`.
async fn books(order: &CkOrder, tx: &Transaction<'_>) -> i64 {
    i64::from(
        CkOrder::find(order.key())
            .on(tx)
            .await
            .unwrap()
            .books_count
            .unwrap_or(0),
    )
}

/// `Topic.find(id).reload.replies_count`.
async fn replies(id: i64, tx: &Transaction<'_>) -> i64 {
    i64::from(
        Topic::find(topic_id(id))
            .on(tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0),
    )
}

async fn unique_replies(id: i64, tx: &Transaction<'_>) -> i64 {
    i64::from(
        Topic::find(topic_id(id))
            .on(tx)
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
        .set(Topic::updated_at, then)
        .set(Topic::written_on, then)
        .update_all()
        .on(tx)
        .await
        .unwrap();
    let topic = Topic::find(topic_id(1)).on(tx).await.unwrap();
    (topic.updated_at.unwrap(), topic.written_on.unwrap())
}

/// The `assert_operator previous, :<, record.reload.attr` of `assert_touching`.
async fn touched(before: (NaiveDateTime, NaiveDateTime), written_on: bool, tx: &Transaction<'_>) {
    let topic = Topic::find(topic_id(1)).on(tx).await.unwrap();
    check_instants(
        "L522",
        Instants::Before,
        before.0,
        topic.updated_at.unwrap(),
    );
    if written_on {
        check_instants(
            "L522#1",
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L48", &(replies(1, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_increment_counter_for_cpk_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = first_orders(1, &tx).await.remove(0);
    let before = books(&order, &tx).await;
    CkOrder::counters([order.key()])
        .add(CkOrder::books_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L55", &(books(&order, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_increment_counter_for_multiple_cpk_model_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let orders = first_orders(2, &tx).await;
    let before = (books(&orders[0], &tx).await, books(&orders[1], &tx).await);
    CkOrder::counters([orders[0].key(), orders[1].key()])
        .add(CkOrder::books_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let after = (books(&orders[0], &tx).await, books(&orders[1], &tx).await);
    check("L62", &both(after.0 - before.0, after.1 - before.1));
}

#[tokio::test]
async fn counter_cache__test_decrement_counter_for_cpk_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = first_orders(1, &tx).await.remove(0);
    let before = books(&order, &tx).await;
    CkOrder::counters([order.key()])
        .add(CkOrder::books_count, -1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L81", &(books(&order, &tx).await - before));
}

/// `Cpk::Order.reset_counters(id, :books)` counts a `has_many :books` over the composite foreign key
/// `[shop_id, order_id]`.
#[tokio::test]
async fn counter_cache__test_reset_counters_for_cpk_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = CrOrder::query()
        .order(CrOrder::shop_id)
        .order(CrOrder::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let books_of = |order: &CrOrder| i64::from(order.books_count.unwrap_or(0));
    // Throw the count off by one, then reset it from the `has_many :books` over `(shop_id, order_id)`.
    CrOrder::counters([order.key()])
        .add(CrOrder::books_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let off = books_of(&order.reload().on(&tx).await.unwrap());
    CrOrder::counters([order.key()])
        .reset(CrOrder::books)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let after = books_of(&order.reload().on(&tx).await.unwrap());
    check("L198", &(after - off));
}

/// The same reset with the key given as strings. A key is its Rust type, so the strings are parsed
/// into `(shop_id, id)` at the boundary, which is where Rails coerces them.
#[tokio::test]
async fn counter_cache__test_reset_counters_for_cpk_model_with_string_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = CrOrder::query()
        .order(CrOrder::shop_id)
        .order(CrOrder::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let books_of = |order: &CrOrder| i64::from(order.books_count.unwrap_or(0));
    check("L205", &(books_of(&order) > 0));
    CrOrder::counters([order.key()])
        .add(CrOrder::books_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let off = books_of(&order.reload().on(&tx).await.unwrap());
    let strings: Vec<String> = vec![order.shop_id.to_string(), order.id.to_string()];
    let parsed: (_, _) = (strings[0].parse().unwrap(), strings[1].parse().unwrap());
    CrOrder::counters([parsed])
        .reset(CrOrder::books)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let after = books_of(&order.reload().on(&tx).await.unwrap());
    check("L210", &(after - off));
}

#[tokio::test]
async fn counter_cache__test_update_counter_for_decrement_for_cpk_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = first_orders(1, &tx).await.remove(0);
    let before = books(&order, &tx).await;
    CkOrder::counters([order.key()])
        .add(CkOrder::books_count, -3)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L247", &(books(&order, &tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_decrement_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .add(Topic::replies_count, -1)
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = replies(1, &tx).await;
    Topic::counters([topic_id(1)])
        .reset(Topic::replies)
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = (replies(1, &tx).await, replies(2, &tx).await);
    Topic::counters([topic_id(1), topic_id(2)])
        .reset(Topic::replies)
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = (replies(1, &tx).await, unique_replies(1, &tx).await);
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .update()
        .on(&tx)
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
        .set(SpecialTopic::title, "Special")
        .create()
        .on(&tx)
        .await
        .unwrap();
    SpecialTopic::counters([special.id])
        .add(SpecialTopic::replies_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let count = |tx| async move {
        SpecialTopic::find(special.id)
            .on(tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0)
    };
    let before = count(&tx).await;
    SpecialTopic::counters([special.id])
        .reset(SpecialTopic::special_replies)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L143", &i64::from(count(&tx).await - before));
}

/// `Car.reset_counters(car.id, :engines)` and `:wheels` (a polymorphic `has_many`). The block's
/// value is `true`; the port reads the car back and holds the stored counter against the rows
/// it counts.
#[tokio::test]
async fn counter_cache__test_reset_counter_with_belongs_to_which_has_class_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let honda: Id<CdCar> = Id::new(loco_orm_conformance::fixtures::cars::HONDA);
    CdCar::counters([honda])
        .reset(CdCar::engines)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let car = CdCar::find(honda).on(&tx).await.unwrap();
    let engines = car.related(CdCar::engines).count().on(&tx).await.unwrap();
    check("L150", &(car.engines_count.map(i64::from) == Some(engines)));
    CdCar::counters([honda])
        .reset(CdCar::wheels)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let car = CdCar::find(honda).on(&tx).await.unwrap();
    let wheels = car.related(CdCar::wheels).count().on(&tx).await.unwrap();
    check("L153", &(i64::from(car.wheels_count) == wheels));
}

#[tokio::test]
async fn counter_cache__test_reset_the_right_counter_if_two_have_the_same_class_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david: Id<DogLover> = Id::new(1);
    let count = async |tx: &_, trained: bool| -> i64 {
        let row = DogLover::find(david).on(tx).await.unwrap();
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    DogLover::counters([david])
        .add(DogLover::trained_dogs_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = count(&tx, false).await;
    DogLover::counters([david])
        .reset(DogLover::bred_dogs)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L164", &(count(&tx, false).await - before));
    let before = count(&tx, true).await;
    DogLover::counters([david])
        .reset(DogLover::trained_dogs)
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(
        Topic::counters([topic_id(1)])
            .reset(Topic::replies)
            .update()
            .on(&tx),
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(
        Topic::counters([topic_id(1)])
            .reset(Topic::replies)
            .touch()
            .update()
            .on(&tx),
    )
    .await;
    check("L187", &(i64::try_from(sql.statements.len()).unwrap()));
}

#[tokio::test]
async fn counter_cache__test_update_counter_with_initial_null_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general: Id<Category> = Id::new(1);
    let category = Category::find(general).on(&tx).await.unwrap();
    let n = category
        .related(Category::categorizations)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L218", &n);
    check("L219", &category.categorizations_count);
    Category::counters([general])
        .add(Category::categorizations_count, n)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L222",
        &Category::find(general)
            .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
    let david = DogLover::find(Id::new(1)).on(&tx).await.unwrap();
    let joanna: Id<DogLover> = Id::new(2);
    let before = DogLover::find(joanna)
        .on(&tx)
        .await
        .unwrap()
        .dogs_count
        .unwrap_or(0);
    david.destroy().on(&tx).await.unwrap();
    let after = DogLover::find(joanna)
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    Subscriber::counters([webster.clone()])
        .add(Subscriber::books_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let count = async |tx: &_| {
        i64::from(
            Subscriber::find(webster.clone())
                .on(tx)
                .await
                .unwrap()
                .books_count,
        )
    };
    let before = count(&tx).await;
    Subscriber::counters([webster.clone()])
        .reset(Subscriber::books)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L273", &(count(&tx).await - before));
}

// `test_the_passed_symbol_needs_to_be_an_association_name_or_counter_name` is the compile-fail row
// `tests/ui/associations__counter_cache__test_the_passed_symbol_needs_to_be_an_association_name_or_counter_name.rs`.

/// `Car.new(engines_count: 0)`, two built engines, `save!`: the saved car's own `engines_count`
/// (L299), then the stored one after a reload (L300).
#[tokio::test]
async fn counter_cache__test_counters_are_updated_both_in_memory_and_in_the_database_on_create() {
    if known_gap(Dialect::Sqlite, "counter-cache-in-memory")
        || known_gap(Dialect::Postgres, "counter-cache-in-memory")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = Graph::create(CdCar::new().set(CdCar::engines_count, Some(0)))
        .has_many(CdCar::engines, CdEngine::new())
        .has_many(CdCar::engines, CdEngine::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L299", &car.engines_count);
    check("L300", &car.reload().on(&tx).await.unwrap().engines_count);
}

/// `Car.new(engines_count: nil)`: the count column starts NULL and the two engines make it 2.
#[tokio::test]
async fn counter_cache__test_counter_caches_are_updated_in_memory_when_the_default_value_is_nil() {
    if known_gap(Dialect::Sqlite, "counter-cache-in-memory")
        || known_gap(Dialect::Postgres, "counter-cache-in-memory")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = Graph::create(CdCar::new().set(CdCar::engines_count, None))
        .has_many(CdCar::engines, CdEngine::new())
        .has_many(CdCar::engines, CdEngine::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L308", &car.engines_count);
    check("L309", &car.reload().on(&tx).await.unwrap().engines_count);
}

/// `aircraft.wheels << Wheel.create!` and `aircraft.wheels.first.destroy`: a polymorphic child
/// moves its parent's `wheels_count` on create and on delete.
#[tokio::test]
async fn counter_cache__test_update_counters_in_a_polymorphic_relationship() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aircraft = CdAircraft::new().create().on(&tx).await.unwrap();
    let wheels = async |tx: &Transaction<'_>| -> i64 {
        i64::from(
            CdAircraft::find(aircraft.id)
                .on(tx)
                .await
                .unwrap()
                .wheels_count,
        )
    };
    let before = wheels(&tx).await;
    CdWheel::new()
        .set(CdWheel::wheelable, CdWheelWheelable::from(aircraft.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L315", &(wheels(&tx).await - before));
    let before = wheels(&tx).await;
    aircraft
        .related(CdAircraft::wheels)
        .order(CdWheel::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap()
        .into_model()
        .destroy()
        .on(&tx)
        .await
        .unwrap();
    check("L319", &(wheels(&tx).await - before));
}

#[tokio::test]
async fn counter_cache__test_removing_association_updates_counter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael: Id<Person> = Id::new(1);
    let before = Person::find(michael)
        .on(&tx)
        .await
        .unwrap()
        .cars_count
        .unwrap_or(0);
    Car::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap()
        .destroy()
        .on(&tx)
        .await
        .unwrap();
    let after = Person::find(michael)
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L339",
        Instants::Equal,
        updated,
        Topic::find(topic_id(1))
            .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L348",
        Instants::Equal,
        updated,
        Topic::find(topic_id(1))
            .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .touch_columns((Topic::updated_at, Topic::written_on))
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .touch_columns((Topic::updated_at, Topic::written_on))
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .touch_columns((Topic::updated_at, Topic::written_on))
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .touch_at(tx.now())
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .touch_columns(Topic::written_on)
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
        .await
        .unwrap();
    Topic::counters([topic_id(1)])
        .reset((Topic::replies, Topic::unique_replies))
        .touch_columns((Topic::updated_at, Topic::written_on))
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .touch_columns((Topic::updated_at, Topic::written_on))
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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
        .touch_columns((Topic::updated_at, Topic::written_on))
        .update()
        .on(&tx)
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
        .update()
        .on(&tx)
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

/// `Person.counter_cache_column?("cars_count")` / `Car.counter_cache_column?("cars_count")`:
/// `Model::counter_cache_columns()` lists the count columns a model keeps for its children.
#[tokio::test]
async fn counter_cache__test_counter_cache_column() {
    let _cx = Cx::new(&[]).await;
    check(
        "L473",
        &Person::counter_cache_columns().contains(&"cars_count"),
    );
    check(
        "L474",
        &Car::counter_cache_columns().contains(&"cars_count"),
    );
}

/// `counter_cache: { active: false }`: the column is kept (L482) but `size`, `count`, `empty?`,
/// `any?` and `none?` each ask the database: five statements.
#[tokio::test]
async fn counter_cache__test_inactive_counter_cache() {
    if known_gap(Dialect::Sqlite, "counter-cache-in-memory")
        || known_gap(Dialect::Postgres, "counter-cache-in-memory")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = Graph::create(CdCar::new())
        .has_many(CdCar::bulbs, CdBulb::new().set(CdBulb::name, "defaulty"))
        .has_many(CdCar::bulbs, CdBulb::new().set(CdBulb::name, "defaulty"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L482", &car.bulbs_count);
    let car = car.reload().on(&tx).await.unwrap();
    let bulbs = || car.related(CdCar::bulbs);
    let (out, sql) = Box::pin(capture(async {
        (
            bulbs().size().on(&tx).await,
            bulbs().count().on(&tx).await,
            bulbs().is_empty().on(&tx).await,
            bulbs().exists().on(&tx).await,
            bulbs().has_none().on(&tx).await,
        )
    }))
    .await;
    check("L485", &sql.statements.len());
    let (size, count, empty, any, none) = out;
    check("L485/0:assert_equal", &size.unwrap());
    check("L485/2:assert_equal", &count.unwrap());
    check("L485/5:refute", &empty.unwrap());
    check("L485/7:assert", &any.unwrap());
    check("L485/10:refute", &none.unwrap());
}

/// `counter_cache: { active: true }`: `size`, `empty?`, `any?` and `none?` are answered from the
/// column with no statement (L502); `count` asks the database (L509). Here only `size` reads the
/// column (`counter-cache-predicates`).
#[tokio::test]
async fn counter_cache__test_active_counter_cache() {
    if known_gap(Dialect::Sqlite, "counter-cache-predicates")
        || known_gap(Dialect::Postgres, "counter-cache-predicates")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = Graph::create(Car::new())
        .has_many(Car::tires, Tire::new())
        .has_many(Car::tires, Tire::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L499", &saved.custom_tires_count);
    let car = saved.reload().on(&tx).await.unwrap();
    let tires = || car.related(Car::tires);
    let ((size, empty, any, none), sql) = Box::pin(capture(async {
        (
            car.assoc(Car::tires).size().on(&tx).await,
            tires().is_empty().on(&tx).await,
            tires().exists().on(&tx).await,
            tires().has_none().on(&tx).await,
        )
    }))
    .await;
    check("L502", &sql.statements.len());
    check("L502/0:assert_equal", &size.unwrap());
    check("L502/3:refute", &empty.unwrap());
    check("L502/5:assert", &any.unwrap());
    check("L502/8:refute", &none.unwrap());
    let (count, sql) = Box::pin(capture(async {
        car.related(Car::tires).count().on(&tx).await
    }))
    .await;
    check("L509", &sql.statements.len());
    check("L509/0:assert_equal", &count.unwrap());
}
