//! Unit CB models (D460): association callbacks on a stored owner (`callbacks_test.rb`).
//!
//! `Project#developers_log` is instance state in Rails; here it is a process log the test clears
//! first (`take_log`), one entry per callback, as `"before_adding#{r.id || '<new>'}"`.
#![allow(missing_docs)]

use loco_orm::__private::SqlType;
use loco_orm::prelude::*;
use loco_orm::{Keyed, Member, Owner};

static LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn push(entry: String) {
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(entry);
}

/// `project.developers_log`, cleared by the read.
pub fn take_log() -> Vec<String> {
    std::mem::take(
        &mut *LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

fn logged(tag: &str, member: Member<'_, CbDeveloper>) -> String {
    let id = member.stored().map_or_else(
        || "<new>".to_owned(),
        |row| crate::ser::bind(&row.key().to_bind()).to_string(),
    );
    format!("{tag}{id}")
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn before_add(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("before_adding", d));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn after_add(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("after_adding", d));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn before_remove(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("before_removing", d));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn after_remove(_: Owner<'_, CbProject>, d: Member<'_, CbDeveloper>) -> Result<()> {
    push(logged("after_removing", d));
    Ok(())
}

/// `Project` (`project.rb`): `developers_with_callbacks`, the habtm with the four callbacks.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(
    developers_with_callbacks: CbDeveloper,
    join_table = "developers_projects",
    foreign_key = "project_id",
    association_foreign_key = "developer_id",
    before_add = before_add,
    after_add = after_add,
    before_remove = before_remove,
    after_remove = after_remove
)]
pub struct CbProject {
    pub id: Id<CbProject>,
    pub name: Option<String>,
}
crate::ser_model!(CbProject);

#[model(table_name = "developers")]
pub struct CbDeveloper {
    pub id: Id<CbDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(CbDeveloper);

// ---- the join model sees the child in its add callbacks (has_many_through_associations_test.rb) ----

fn join_sees_pet(join: Member<'_, CbPetTreasure>) -> Result<()> {
    // `raise "No pet!" if added.pet.nil?`
    let pet = match join {
        Member::New(values) => values.get(CbPetTreasure::pet_id),
        Member::Stored(row) => row.pet_id,
    };
    if pet.is_none() {
        return Err(Error::aborted::<CbPetTreasure>(loco_orm::model::Op::Create));
    }
    Ok(())
}
fn check_pet(_: Owner<'_, CbTreasure>, join: Member<'_, CbPetTreasure>) -> Result<()> {
    join_sees_pet(join)
}
fn check_pet_after(_: Owner<'_, CbTreasureAfter>, join: Member<'_, CbPetTreasure>) -> Result<()> {
    join_sees_pet(join)
}

/// `Pet`, keyed on `pet_id`.
#[model(table_name = "pets")]
pub struct CbPet {
    #[primary_key]
    pub pet_id: Id<CbPet>,
    pub name: Option<String>,
    pub owner_id: Option<i64>,
    pub integer: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CbPet);

/// `PetTreasure`: `belongs_to :pet`.
#[model(table_name = "pets_treasures")]
#[belongs_to(pet: CbPet, foreign_key = pet_id)]
pub struct CbPetTreasure {
    pub id: Id<CbPetTreasure>,
    pub treasure_id: Option<i64>,
    pub pet_id: Option<Id<CbPet>>,
    pub rainbow_color: Option<String>,
}
crate::ser_model!(CbPetTreasure);

/// `SentientTreasure` with `before_add: :check_pet!` on the join association.
#[model(table_name = "treasures")]
#[has_many(pet_treasures: CbPetTreasure, foreign_key = treasure_id, before_add = check_pet)]
#[has_many(pets: CbPet, through = pet_treasures, source = pet)]
pub struct CbTreasure {
    pub id: Id<CbTreasure>,
    pub name: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
}
crate::ser_model!(CbTreasure);

/// `SentientTreasure` with `after_add: :check_pet!` on the join association.
#[model(table_name = "treasures")]
#[has_many(pet_treasures: CbPetTreasure, foreign_key = treasure_id, after_add = check_pet_after)]
#[has_many(pets: CbPet, through = pet_treasures, source = pet)]
pub struct CbTreasureAfter {
    pub id: Id<CbTreasureAfter>,
    pub name: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
}
crate::ser_model!(CbTreasureAfter);

// ---- `after_initialize` sees the association's key (has_one_associations_test L709) ---------

/// The `car_id` the last `Bulb.after_initialize` saw (`attributes_after_initialize["car_id"]`).
pub static BULB_CAR_ID: std::sync::Mutex<Option<i64>> = std::sync::Mutex::new(None);

/// `Car`: `has_one :bulb`.
#[model(table_name = "cars")]
#[has_one(bulb: CbBulb, foreign_key = car_id)]
#[has_many(bulbs: CbBulb, foreign_key = car_id)]
pub struct CbCar {
    pub id: Id<CbCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CbCar);

/// `Bulb`: `after_initialize { @attributes_after_initialize = attributes.dup }`.
#[model(table_name = "bulbs", callbacks)]
#[belongs_to(car: CbCar, foreign_key = car_id)]
pub struct CbBulb {
    #[column(name = "ID")]
    pub id: Id<CbBulb>,
    pub car_id: Option<Id<CbCar>>,
    pub name: Option<String>,
}
crate::ser_model!(CbBulb);

impl Callbacks for CbBulb {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_build(|values| {
            *BULB_CAR_ID
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                values.get(Self::car_id).map(|id| *id.get());
        });
    }
}

// ---- `Comment.joins(:post).merge(Post.preload(:readers))` (relations_test.rb L711) ------------

/// `Reader` of a `MpPost`.
#[model(table_name = "readers")]
pub struct MpReader {
    pub id: Id<MpReader>,
    pub post_id: i32,
    pub person_id: i32,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
crate::ser_model!(MpReader);

/// `Post`: `has_many :readers`.
#[model(table_name = "posts")]
#[has_many(readers: MpReader, foreign_key = post_id)]
pub struct MpPost {
    pub id: Id<MpPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(MpPost);

/// `Comment`: `belongs_to :post`.
#[model(table_name = "comments")]
#[belongs_to(post: MpPost)]
pub struct MpComment {
    pub id: Id<MpComment>,
    pub post_id: Id<MpPost>,
    pub body: String,
}
crate::ser_model!(MpComment);
