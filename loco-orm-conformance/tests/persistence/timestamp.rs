//! `timestamp_test.rb`.
//!
//! Most rows here only assert on a recorded instant (`refute_equal`/`assert_equal` of
//! `updated_at`), and the oracle skips a volatile value, so a port of those proves
//! nothing under `ORACLE_PERTURB`. They are `known_gap`s where loco-orm cannot express
//! the setup, and the rows with a stable assertion are ported.

use loco_orm::raw;
use loco_orm_conformance::ar::assoc::r2::TouchDeveloper;
use loco_orm_conformance::ar::cr::{CrBook, CrOrder};
use loco_orm_conformance::ar::lt::{
    LtBornOnUpdate, LtBornPerson, LtBornSaved, LtCar, LtCountedOwner, LtCountedPet,
    LtNoopDeveloper, LtOwner, LtPet, LtSaveMutating, LtTouchWheel, LtTouchWheelWheelable, LtToy,
    LtUpdateMutating,
};
use loco_orm_conformance::models::Car;
use loco_orm_conformance::oracle::{check_instant_set, check_instants, Instants};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["developers", "owners", "pets", "toys", "cars", "tasks"];

/// The clock of the rows below (Rails' `travel_to`): every stamp a write makes is this instant.
fn now() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

/// An instant before the clock's (`3.days.ago`, `Time.now.prev_month`).
fn earlier() -> NaiveDateTime {
    now().naive_utc() - chrono::Duration::days(3)
}

/// A stamp the row must hold.
fn stamp(at: Option<NaiveDateTime>) -> NaiveDateTime {
    at.unwrap_or_default()
}

/// `@developer = Developer.first; @developer.update_columns(updated_at: Time.now.prev_month)`.
async fn stale_developer(tx: &Transaction<'_>) -> TouchDeveloper {
    let developer = TouchDeveloper::first().on(tx).await.unwrap().unwrap();
    developer
        .change()
        .set(TouchDeveloper::legacy_updated_at, Some(earlier()))
        .update()
        .on(tx)
        .await
        .unwrap()
        .reload()
        .on(tx)
        .await
        .unwrap()
}

/// `pet.owner`.
async fn owner_of(pet: &LtPet, tx: &Transaction<'_>) -> LtOwner {
    LtOwner::find(pet.owner_id.unwrap()).on(tx).await.unwrap()
}

/// `TimestampAttributePost`: a table with no timestamp columns, so none can be written.
#[model(table_name = "timestamp_attribute_posts")]
pub struct TimestampAttributePost {
    pub id: Id<TimestampAttributePost>,
}

#[tokio::test]
async fn timestamp__test_do_not_write_timestamps_on_save_if_they_are_not_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_example_table`: the table exists for the block only (the transaction). `post.save!`
    // must not try to write `created_at` / `updated_at`: the insert names only the key, and the
    // model declares no stamp column to read (`attr_accessor` stays nil).
    let (created, sql) = capture(async {
        raw::execute("create table timestamp_attribute_posts(id integer primary key)")
            .run()
            .on(&tx)
            .await?;
        TimestampAttributePost::new()
            .set(TimestampAttributePost::id, Id::new(1))
            .create()
            .on(&tx)
            .await
    })
    .await;
    created.unwrap();
    check_sql("L649", &sql);
    check("L649", &TimestampAttributePost::CREATED_AT.first());
    check("L650", &TimestampAttributePost::UPDATED_AT.first());
}

#[tokio::test]
async fn timestamp__test_touching_a_record_without_timestamps_is_unexceptional() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `Car` manages no timestamp, so `touch` has nothing to write: it hands the row back.
    let car = Car::first().on(&tx).await.unwrap().unwrap();
    check("L152", &car.touch().on(&tx).await.map(|_| true));
}

// The two rows below assert on a clock reading (`refute_equal` / `assert_equal` of
// `updated_at`). The oracle records it as volatile and skips it, so a port would pass under
// `ORACLE_PERTURB`; both stay gaps. `loco-orm/tests/w2a_persistence.rs` covers the behaviour
// on `#[timestamp(updated)] legacy_updated_at` (the `alias_attribute` case) on both dialects.

#[tokio::test]
async fn timestamp__test_saving_a_changed_record_updates_its_timestamp() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let saved = developer
        .change()
        .set(TouchDeveloper::name, "Jack Bauer")
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L29",
        Instants::NotEqual,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_a_unchanged_record_doesnt_update_its_timestamp() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let saved = developer
        .change()
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L35",
        Instants::Equal,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_an_unchanged_record_with_a_mutating_before_save_callback_updates_its_timestamp(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `klass.create!` with the stamp an earlier time than the clock's (Rails `travel(1.second)`).
    let developer = LtSaveMutating::new()
        .set(LtSaveMutating::legacy_updated_at, Some(earlier()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let previously_updated_at = stamp(developer.legacy_updated_at);
    // `@developer.save!`: the record that comes back, not read again, holds what the callback set.
    let previous_name = developer.name.clone();
    let saved = developer.change().update().on(&tx).await.unwrap();
    check(
        "L245",
        &saved.name.clone().filter(|_| saved.name != previous_name),
    );
    check_instants(
        "L246",
        Instants::NotEqual,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_an_unchanged_record_with_a_mutating_before_update_callback_updates_its_timestamp(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `klass.create!` with the stamp an earlier time than the clock's (Rails `travel(1.second)`).
    let developer = LtUpdateMutating::new()
        .set(LtUpdateMutating::legacy_updated_at, Some(earlier()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let saved = developer
        .change()
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check("L275", &saved.name);
    check_instants(
        "L276",
        Instants::NotEqual,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_an_unchanged_record_with_a_non_mutating_before_update_callback_does_not_update_its_timestamp(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `klass.create!`, with the stamp an earlier time than the clock's (Rails `travel(1.second)`).
    let developer = LtNoopDeveloper::new()
        .set(LtNoopDeveloper::legacy_updated_at, Some(earlier()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let saved = developer
        .change()
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L300",
        Instants::Equal,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_a_record_with_a_belongs_to_that_specifies_touching_the_parent_should_update_the_parent_updated_at(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let pet = LtPet::first().on(&tx).await.unwrap().unwrap();
    let owner = owner_of(&pet, &tx).await;
    let previously_owner_updated_at = stamp(owner.updated_at);
    pet.change()
        .set(LtPet::name, "Fluffy the Third")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let owner = owner.reload().on(&tx).await.unwrap();
    check_instants(
        "L313",
        Instants::NotEqual,
        previously_owner_updated_at,
        stamp(owner.updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_destroying_a_record_with_a_belongs_to_that_specifies_touching_the_parent_should_update_the_parent_updated_at(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let pet = LtPet::first().on(&tx).await.unwrap().unwrap();
    let owner = owner_of(&pet, &tx).await;
    let previously_owner_updated_at = stamp(owner.updated_at);
    pet.destroy().on(&tx).await.unwrap();
    let owner = owner.reload().on(&tx).await.unwrap();
    check_instants(
        "L325",
        Instants::NotEqual,
        previously_owner_updated_at,
        stamp(owner.updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_touching_a_record_with_a_belongs_to_that_uses_a_counter_cache_should_update_the_parent(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `owners.use_count` is the counter column the Rails test names; the schema has none.
    raw::execute("alter table owners add column use_count integer not null default 0")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let pet = LtCountedPet::first().on(&tx).await.unwrap().unwrap();
    let owner = LtCountedOwner::find(pet.owner_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    let owner = owner
        .change()
        .set(LtCountedOwner::happy_at, Some(earlier()))
        .set(LtCountedOwner::updated_at, Some(earlier()))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let previously_owner_updated_at = stamp(owner.updated_at);
    pet.change()
        .set(LtCountedPet::name, "I'm a parrot")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let owner = owner.reload().on(&tx).await.unwrap();
    check_instants(
        "L372",
        Instants::NotEqual,
        previously_owner_updated_at,
        stamp(owner.updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_touching_a_record_touches_parent_record_and_grandparent_record() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let toy = LtToy::first().on(&tx).await.unwrap().unwrap();
    let pet = LtPet::find(toy.pet_id.unwrap()).on(&tx).await.unwrap();
    let owner = owner_of(&pet, &tx).await;
    let time = earlier();
    let owner = owner
        .change()
        .set(LtOwner::updated_at, Some(time))
        .update()
        .on(&tx)
        .await
        .unwrap();
    toy.touch().on(&tx).await.unwrap();
    let owner = owner.reload().on(&tx).await.unwrap();
    check_instants("L390", Instants::NotEqual, time, stamp(owner.updated_at));
}

#[tokio::test]
async fn timestamp__test_touching_a_record_touches_polymorphic_record() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let toy = LtToy::first().on(&tx).await.unwrap().unwrap();
    let time = earlier();
    let toy = toy
        .change()
        .set(LtToy::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let wheel = LtTouchWheel::new()
        .set(
            LtTouchWheel::wheelable,
            LtTouchWheelWheelable::from(toy.toy_id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    wheel.touch().on(&tx).await.unwrap();
    let toy = toy.reload().on(&tx).await.unwrap();
    check_instants("L412", Instants::NotEqual, time, toy.updated_at);
}

#[tokio::test]
async fn timestamp__test_changing_parent_of_a_record_touches_both_new_and_old_parent_record() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let toy1 = LtToy::find(Id::new(1)).on(&tx).await.unwrap();
    let old_pet = LtPet::find(toy1.pet_id.unwrap()).on(&tx).await.unwrap();
    let toy2 = LtToy::find(Id::new(2)).on(&tx).await.unwrap();
    let new_pet = LtPet::find(toy2.pet_id.unwrap()).on(&tx).await.unwrap();
    let time = earlier();
    let old_pet = old_pet
        .change()
        .set(LtPet::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let new_pet = new_pet
        .change()
        .set(LtPet::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    toy1.change()
        .set(LtToy::pet_id, Some(new_pet.pet_id))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let old_pet = old_pet.reload().on(&tx).await.unwrap();
    let new_pet = new_pet.reload().on(&tx).await.unwrap();
    check_instants("L437", Instants::NotEqual, time, new_pet.updated_at);
    check_instants("L438", Instants::NotEqual, time, old_pet.updated_at);
}

#[tokio::test]
async fn timestamp__test_changing_parent_of_a_record_touches_both_new_and_old_polymorphic_parent_record_changes_within_same_class(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let car1 = LtCar::find(Id::new(1)).on(&tx).await.unwrap();
    let car2 = LtCar::find(Id::new(2)).on(&tx).await.unwrap();
    let wheel = LtTouchWheel::new()
        .set(
            LtTouchWheel::wheelable,
            LtTouchWheelWheelable::from(car1.id),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = earlier();
    let car1 = car1.reload().on(&tx).await.unwrap();
    let car1 = car1
        .change()
        .set(LtCar::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let car2 = car2
        .change()
        .set(LtCar::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    wheel
        .change()
        .set(
            LtTouchWheel::wheelable,
            LtTouchWheelWheelable::from(car2.id),
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let car1 = car1.reload().on(&tx).await.unwrap();
    let car2 = car2.reload().on(&tx).await.unwrap();
    check_instants("L464", Instants::NotEqual, time, car1.updated_at);
    check_instants("L465", Instants::NotEqual, time, car2.updated_at);
}

#[tokio::test]
async fn timestamp__test_changing_parent_of_a_record_touches_both_new_and_old_polymorphic_parent_record_changes_with_other_class(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let car = LtCar::find(Id::new(1)).on(&tx).await.unwrap();
    let toy = LtToy::find(Id::new(3)).on(&tx).await.unwrap();
    let wheel = LtTouchWheel::new()
        .set(LtTouchWheel::wheelable, LtTouchWheelWheelable::from(car.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = earlier();
    let car = car.reload().on(&tx).await.unwrap();
    let car = car
        .change()
        .set(LtCar::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let toy = toy
        .change()
        .set(LtToy::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    wheel
        .change()
        .set(
            LtTouchWheel::wheelable,
            LtTouchWheelWheelable::from(toy.toy_id),
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let car = car.reload().on(&tx).await.unwrap();
    let toy = toy.reload().on(&tx).await.unwrap();
    check_instants("L495", Instants::NotEqual, time, car.updated_at);
    check_instants("L496", Instants::NotEqual, time, toy.updated_at);
}

#[tokio::test]
async fn timestamp__test_clearing_association_touches_the_old_record() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let toy = LtToy::find(Id::new(1)).on(&tx).await.unwrap();
    let pet = LtPet::find(toy.pet_id.unwrap()).on(&tx).await.unwrap();
    let time = earlier();
    let pet = pet
        .change()
        .set(LtPet::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    toy.change()
        .set(LtToy::pet_id, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let pet = pet.reload().on(&tx).await.unwrap();
    check_instants("L516", Instants::NotEqual, time, pet.updated_at);
}

#[tokio::test]
async fn timestamp__test_timestamp_column_values_are_present_in_create_callbacks() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let person = LtBornPerson::new()
        .set(LtBornPerson::first_name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instant_set("L529", person.born_at);
}

#[tokio::test]
async fn timestamp__test_timestamp_column_values_are_present_in_update_callbacks() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let person = LtBornOnUpdate::new()
        .set(LtBornOnUpdate::first_name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let person = person
        .change()
        .set(LtBornOnUpdate::first_name, "John")
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instant_set("L543", person.born_at);
}

#[tokio::test]
async fn timestamp__test_timestamp_column_values_are_present_in_save_callbacks() {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    let person = LtBornSaved::new()
        .set(LtBornSaved::first_name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instant_set("L556", person.born_at);
}

#[tokio::test]
async fn timestamp__test_saving_cpk_record_with_touching_should_touch_parent() {
    let cx = Cx::at(&["cpk_orders", "cpk_books"], now()).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(3))
        .set(CrBook::id, 4)
        .set(CrBook::order_id, Some(2))
        .set(CrBook::shop_id, Some(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = earlier();
    let order = order
        .change()
        .set(CrOrder::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    book.change()
        .set(CrBook::title, "Updated Title")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let order = order.reload().on(&tx).await.unwrap();
    check_instants("L585", Instants::NotEqual, time, order.updated_at);
}

#[tokio::test]
async fn timestamp__test_destroying_cpk_record_with_touching_should_touch_parent() {
    let cx = Cx::at(&["cpk_orders", "cpk_books"], now()).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(3))
        .set(CrBook::id, 4)
        .set(CrBook::order_id, Some(2))
        .set(CrBook::shop_id, Some(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = earlier();
    let order = order
        .change()
        .set(CrOrder::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    book.destroy().on(&tx).await.unwrap();
    let order = order.reload().on(&tx).await.unwrap();
    check_instants("L599", Instants::NotEqual, time, order.updated_at);
}

#[tokio::test]
async fn timestamp__test_changing_cpk_parent_touches_both_new_and_old_parent_when_one_fk_component_changes(
) {
    let cx = Cx::at(&["cpk_orders", "cpk_books"], now()).await;
    let tx = cx.tx().await;
    let old_order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let new_order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 3)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(3))
        .set(CrBook::id, 4)
        .set(CrBook::order_id, Some(2))
        .set(CrBook::shop_id, Some(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = earlier();
    let old_order = old_order
        .change()
        .set(CrOrder::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let new_order = new_order
        .change()
        .set(CrOrder::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    book.assoc(CrBook::order)
        .set(&new_order)
        .on(&tx)
        .await
        .unwrap();
    let old_order = old_order.reload().on(&tx).await.unwrap();
    let new_order = new_order.reload().on(&tx).await.unwrap();
    check_instants("L615", Instants::NotEqual, time, old_order.updated_at);
    check_instants("L616", Instants::NotEqual, time, new_order.updated_at);
}

#[tokio::test]
async fn timestamp__test_changing_cpk_parent_touches_both_new_and_old_parent_when_all_fk_components_change(
) {
    let cx = Cx::at(&["cpk_orders", "cpk_books"], now()).await;
    let tx = cx.tx().await;
    let old_order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let new_order = CrOrder::new()
        .set(CrOrder::shop_id, 3)
        .set(CrOrder::id, 4)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(3))
        .set(CrBook::id, 4)
        .set(CrBook::order_id, Some(2))
        .set(CrBook::shop_id, Some(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let time = earlier();
    let old_order = old_order
        .change()
        .set(CrOrder::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let new_order = new_order
        .change()
        .set(CrOrder::updated_at, time)
        .update()
        .on(&tx)
        .await
        .unwrap();
    book.assoc(CrBook::order)
        .set(&new_order)
        .on(&tx)
        .await
        .unwrap();
    let old_order = old_order.reload().on(&tx).await.unwrap();
    let new_order = new_order.reload().on(&tx).await.unwrap();
    check_instants("L632", Instants::NotEqual, time, old_order.updated_at);
    check_instants("L633", Instants::NotEqual, time, new_order.updated_at);
}

// ---- `timestamp_attributes_*_in_model` (D120): the model's declared stamp columns -----------

use loco_orm_conformance::ar::assoc::s2::StampedToy;

#[tokio::test]
async fn timestamp__test_timestamp_attributes_for_create_in_model() {
    let _cx = Cx::new(&["toys"]).await;
    let names: Vec<&str> = StampedToy::CREATED_AT.to_vec();
    check("L561", &names);
}

#[tokio::test]
async fn timestamp__test_timestamp_attributes_for_update_in_model() {
    let _cx = Cx::new(&["toys"]).await;
    let names: Vec<&str> = StampedToy::UPDATED_AT.to_vec();
    check("L566", &names);
}

#[tokio::test]
async fn timestamp__test_all_timestamp_attributes_in_model() {
    let _cx = Cx::new(&["toys"]).await;
    let all: Vec<&str> = StampedToy::CREATED_AT
        .iter()
        .chain(StampedToy::UPDATED_AT)
        .copied()
        .collect();
    check("L571", &all);
}

/// `DeveloperCalledJamis`: `developers` with the aliased stamp columns and
/// `default_scope { where(name: "Jamis") }`.
#[model(table_name = "developers", default_scope = jamis_only)]
pub struct JamisDeveloper {
    pub id: Id<JamisDeveloper>,
    pub name: Option<String>,
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
fn jamis_only(q: Query<JamisDeveloper>) -> Query<JamisDeveloper> {
    q.filter(JamisDeveloper::name.eq("Jamis"))
}

#[tokio::test]
async fn timestamp__test_touching_a_record_with_default_scope_that_excludes_it_updates_its_timestamp(
) {
    let cx = Cx::at(FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `update_columns` of both stamps: a plain save would restamp `updated_on` with the clock.
    let first = TouchDeveloper::first().on(&tx).await.unwrap().unwrap();
    let stale = first
        .change()
        .set(TouchDeveloper::legacy_updated_at, Some(earlier()))
        .set(TouchDeveloper::legacy_updated_on, Some(earlier()))
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    let previously_updated_at = stamp(stale.legacy_updated_at);
    // `@developer.becomes(DeveloperCalledJamis)`: the same row read through the scoped model,
    // which its default scope excludes (the row is not Jamis).
    let developer = JamisDeveloper::unscoped()
        .filter(JamisDeveloper::id.eq(Id::<JamisDeveloper>::new(stale.id.into_inner())))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let touched = developer.touch_saved().on(&tx).await.unwrap();
    check_instants(
        "L59",
        Instants::NotEqual,
        previously_updated_at,
        stamp(touched.legacy_updated_at),
    );
    check("L61", &touched.has_saved_changes());
    let mut keys: Vec<&str> = touched
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L62", &keys);
    loco_orm_conformance::oracle::unchecked(
        "L60",
        &["refute_predicate"],
        "a saved record holds no unsaved changes: they live in the changeset, so there is nothing to ask",
    );
    let reloaded = JamisDeveloper::unscoped()
        .filter(JamisDeveloper::id.eq(Id::<JamisDeveloper>::new(stale.id.into_inner())))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_instants(
        "L65",
        Instants::NotEqual,
        previously_updated_at,
        stamp(reloaded.legacy_updated_at),
    );
}
