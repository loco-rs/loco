//! Unit LT (D189): the `locking_test` / `timestamp_test` models that the shared `ar` models do
//! not cover. Every model here is `people`, `owners`, `pets`, `toys`, `developers`, `wheels` or
//! `cars` with the one declaration the Rails test relies on.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `StringKeyObject`: a string primary key with an optimistic lock.
#[model(table_name = "string_key_objects")]
pub struct LtStringKey {
    #[primary_key]
    pub id: String,
    pub name: Option<String>,
    #[lock_version]
    pub lock_version: i32,
}
crate::ser_model!(LtStringKey);

/// `Reference`: `references` is a reserved word; the row locks on `lock_version`.
#[model(table_name = "references")]
pub struct LtReference {
    pub id: Id<LtReference>,
    pub person_id: Option<i32>,
    pub job_id: Option<i32>,
    pub favorite: Option<bool>,
    #[lock_version]
    pub lock_version: Option<i32>,
}
crate::ser_model!(LtReference);

/// `Person` after `add_column :people, :test_count` (`counter_test`).
#[model(table_name = "people")]
pub struct LtCountedPerson {
    pub id: Id<LtCountedPerson>,
    pub first_name: String,
    #[column(default)]
    pub test_count: i32,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtCountedPerson);

/// `Person` after `add_column :people, :personal_legacy_things_count`, with its
/// `has_many :personal_legacy_things, dependent: :destroy`.
#[model(table_name = "people")]
#[has_many(personal_legacy_things: LtLegacyThing, foreign_key = person_id, dependent = delete)]
pub struct LtDependentPerson {
    pub id: Id<LtDependentPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[lock_version]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: i32,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[column(default)]
    pub personal_legacy_things_count: i32,
}
crate::ser_model!(LtDependentPerson);

/// `PersonalLegacyThing`: `locking_column = :version`, `belongs_to :person, counter_cache: true`.
#[model(table_name = "personal_legacy_things")]
#[belongs_to(person: LtDependentPerson, foreign_key = person_id, counter_cache = personal_legacy_things_count)]
pub struct LtLegacyThing {
    pub id: Id<LtLegacyThing>,
    pub tps_report_number: Option<i32>,
    pub person_id: Option<Id<LtDependentPerson>>,
    #[lock_version]
    pub version: i32,
}
crate::ser_model!(LtLegacyThing);

/// `Car` with the optimistic lock and `has_many :wheels, as: :wheelable, dependent: :destroy`.
#[model(table_name = "cars")]
#[has_many(wheels: LtWheel, as = wheelable, dependent = delete)]
pub struct LtCar {
    pub id: Id<LtCar>,
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtCar);

/// `Wheel`: `belongs_to :wheelable, polymorphic: true`.
#[model(table_name = "wheels")]
pub struct LtWheel {
    pub id: Id<LtWheel>,
    pub size: Option<i32>,
    #[polymorphic(LtCar)]
    pub wheelable: LtWheelWheelable,
}
crate::ser_model!(LtWheel);

/// `attribute :wheels_owned_at, :datetime, default: -> { Time.now }` (Rails' `Car` model).
#[must_use]
pub fn lt_time_now() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}

/// `Car` for `test_counter_cache_with_touch_and_lock_version`: the optimistic lock and
/// `has_many :wheels, as: :wheelable`.
#[model(table_name = "cars")]
#[has_many(wheels: LtCtWheel, as = wheelable)]
pub struct LtCtCar {
    pub id: Id<LtCtCar>,
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(initial = lt_time_now)]
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtCtCar);

/// `Wheel`: `belongs_to :wheelable, polymorphic: true, counter_cache: true, touch:
/// :wheels_owned_at` (counter, stamp and lock in one `UPDATE`).
#[model(table_name = "wheels")]
pub struct LtCtWheel {
    pub id: Id<LtCtWheel>,
    pub size: Option<i32>,
    #[polymorphic(LtCtCar, counter_cache = wheels_count, touch = wheels_owned_at)]
    pub wheelable: Option<LtCtWheelable>,
}
crate::ser_model!(LtCtWheel);

// ---- timestamp_test ---------------------------------------------------------------------------

/// `developers` with `Developer::TimestampAliases` (`created_at`/`updated_at` are the
/// `legacy_` columns) managed, and a `before_update` hook that changes nothing.
#[model(table_name = "developers", callbacks)]
pub struct LtNoopDeveloper {
    pub id: Id<LtNoopDeveloper>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(LtNoopDeveloper);

impl Callbacks for LtNoopDeveloper {
    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }
}

/// `Owner` with `updated_at` managed (Rails stamps it; the shared skeleton does not).
#[model(table_name = "owners")]
pub struct LtOwner {
    #[primary_key]
    pub owner_id: Id<LtOwner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
}
crate::ser_model!(LtOwner);

/// `Pet`: `belongs_to :owner, touch: true`.
#[model(table_name = "pets")]
#[belongs_to(owner: LtOwner, foreign_key = owner_id, touch)]
pub struct LtPet {
    #[primary_key]
    pub pet_id: Id<LtPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<LtOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtPet);

/// `Toy`: `belongs_to :pet, touch: true`.
#[model(table_name = "toys")]
#[belongs_to(pet: LtPet, foreign_key = pet_id, touch)]
pub struct LtToy {
    #[primary_key]
    pub toy_id: Id<LtToy>,
    pub name: Option<String>,
    pub pet_id: Option<Id<LtPet>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtToy);

/// `people` with `born_at` set from `created_at` in a `before_create` hook.
#[model(table_name = "people", callbacks)]
pub struct LtBornPerson {
    pub id: Id<LtBornPerson>,
    pub first_name: String,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtBornPerson);

impl Callbacks for LtBornPerson {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if let Some(created_at) = new.get(Self::created_at) {
            new.set(Self::born_at, created_at);
        }
        Ok(())
    }
}

/// `people` with `born_at` set from `created_at` in a `before_update` hook.
#[model(table_name = "people", callbacks)]
pub struct LtBornOnUpdate {
    pub id: Id<LtBornOnUpdate>,
    pub first_name: String,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtBornOnUpdate);

impl Callbacks for LtBornOnUpdate {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        let created_at = changes.record().map(|r| r.created_at);
        if let Some(created_at) = created_at {
            changes.set(Self::born_at, created_at);
        }
        Ok(())
    }
}

/// `Owner` after `add_column :owners, :use_count` (`counter_cache: :use_count`).
#[model(table_name = "owners")]
pub struct LtCountedOwner {
    #[primary_key]
    pub owner_id: Id<LtCountedOwner>,
    pub name: Option<String>,
    #[column(default)]
    pub use_count: i32,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
}
crate::ser_model!(LtCountedOwner);

/// `Pet` with `belongs_to :owner, counter_cache: :use_count, touch: true`.
#[model(table_name = "pets")]
#[belongs_to(owner: LtCountedOwner, foreign_key = owner_id, counter_cache = use_count, touch)]
pub struct LtCountedPet {
    #[primary_key]
    pub pet_id: Id<LtCountedPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<LtCountedOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtCountedPet);

/// `Wheel`: `belongs_to :wheelable, polymorphic: true, touch: true`, closed over `Car` and `Toy`.
#[model(table_name = "wheels")]
pub struct LtTouchWheel {
    pub id: Id<LtTouchWheel>,
    pub size: Option<i32>,
    #[polymorphic(LtCar, LtToy, touch)]
    pub wheelable: LtTouchWheelWheelable,
}
crate::ser_model!(LtTouchWheel);

/// `developers` with `before_save :change_name` (an existing row's name becomes "Jack Bauer")
/// and the aliased stamps managed (`timestamp_test`).
#[model(table_name = "developers", callbacks)]
pub struct LtSaveMutating {
    pub id: Id<LtSaveMutating>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(LtSaveMutating);

impl Callbacks for LtSaveMutating {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            // `return if new_record?`
            if draft.record().is_some() {
                draft.set(Self::name, "Jack Bauer");
            }
            Ok(())
        });
    }
}

/// `developers` with `before_update :change_name`, the stamps managed.
#[model(table_name = "developers", callbacks)]
pub struct LtUpdateMutating {
    pub id: Id<LtUpdateMutating>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(LtUpdateMutating);

impl Callbacks for LtUpdateMutating {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        changes.set(Self::name, "Jack Bauer");
        Ok(())
    }
}

/// `people` with `before_create` through the save chain (`before_save` on a new record).
#[model(table_name = "people", callbacks)]
pub struct LtBornSaved {
    pub id: Id<LtBornSaved>,
    pub first_name: String,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(LtBornSaved);

impl Callbacks for LtBornSaved {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            if draft.record().is_none()
                && let Some(created_at) = draft.get(Self::created_at)
            {
                draft.set(Self::born_at, created_at);
            }
            Ok(())
        });
    }
}
