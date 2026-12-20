//! Unit XF: nested-attributes models (`nested_attributes_test.rb`) for an owner-method `reject_if`,
//! a transient child attribute handed to the destroy callback, and a numeric nested column.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]
use loco_orm::prelude::*;
use std::sync::{Mutex, PoisonError};

/// `reject_if: :new_record?`.
#[must_use]
pub const fn new_record(owner: Option<&XfPirate>, _: &XfShipParams) -> bool {
    owner.is_none()
}

/// `Pirate#reject_empty_ships_on_create`: `attributes.delete("_reject_me_if_new").present? && !persisted?`.
#[must_use]
pub fn reject_empty_ships_on_create(owner: Option<&XfPirate>, ship: &XfShipParams) -> bool {
    ship.reject_me_if_new.flatten() == Some(true) && owner.is_none()
}

#[model(table_name = "pirates", params)]
#[has_one(ship_if_new: XfShip, foreign_key = pirate_id, nested(reject_if_of = new_record))]
#[has_one(ship_on_create: XfShip, foreign_key = pirate_id, nested(reject_if_of = reject_empty_ships_on_create))]
pub struct XfPirate {
    pub id: Id<XfPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i64>,
    pub non_validated_parrot_id: Option<i64>,
    #[timestamp(none)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(XfPirate);

#[model(table_name = "ships", params)]
pub struct XfShip {
    pub id: Id<XfShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<XfPirate>>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<i64>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_on: Option<NaiveDateTime>,
    /// The `_reject_me_if_new` key the owner's method reads; never a column.
    #[transient]
    pub reject_me_if_new: Option<bool>,
}
crate::ser_model!(XfShip);

/// `Human.accepts_nested_attributes_for(:interests)`.
#[model(table_name = "humans", params)]
#[has_many(interests: XfInterest, foreign_key = human_id, nested)]
pub struct XfHuman {
    pub id: Id<XfHuman>,
    pub name: Option<String>,
}
crate::ser_model!(XfHuman);

/// `Interest`, `zine_id` numeric.
#[model(table_name = "interests", params)]
pub struct XfInterest {
    pub id: Id<XfInterest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<XfHuman>>,
    pub zine_id: Option<i32>,
}
crate::ser_model!(XfInterest);

/// `Owner`: `accepts_nested_attributes_for :pets, allow_destroy: true` (key `owner_id`).
#[model(table_name = "owners")]
#[has_many(pets: XfPet, foreign_key = owner_id, nested(allow_destroy))]
pub struct XfOwner {
    #[primary_key]
    pub owner_id: Id<XfOwner>,
    pub name: Option<String>,
}
crate::ser_model!(XfOwner);

static AFTER_DESTROY_OUTPUT: Mutex<Option<String>> = Mutex::new(None);

/// `Pet.after_destroy_output`.
pub fn pet_after_destroy_output() -> Option<String> {
    AFTER_DESTROY_OUTPUT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn reset_pet_after_destroy_output() {
    *AFTER_DESTROY_OUTPUT
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
}

/// `Pet`: `attr_accessor :current_user`, `after_destroy { Pet.after_destroy_output = current_user }`.
#[model(table_name = "pets", params, callbacks)]
pub struct XfPet {
    #[primary_key]
    pub pet_id: Id<XfPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<XfOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[transient]
    pub current_user: Option<String>,
}
crate::ser_model!(XfPet);

impl Callbacks for XfPet {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_destroy(|pet| {
            AFTER_DESTROY_OUTPUT
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone_from(&pet.current_user);
            Ok(())
        });
    }
}

// ---- nested attributes that name a record by a text key (`stub(:id, "ABC1X")`) ---------------------

/// A parent keyed on text, with a `has_one` and a `has_many` of text-keyed children.
#[model(table_name = "xf_s_parents", params)]
#[has_one(kid: XfSKid, foreign_key = parent_code, nested)]
#[has_many(kids: XfSKid, foreign_key = parent_code, nested)]
pub struct XfSParent {
    #[primary_key]
    pub code: String,
    pub name: Option<String>,
}
crate::ser_model!(XfSParent);

/// A text-keyed child, with a nested `belongs_to` to a text-keyed parent.
#[model(table_name = "xf_s_kids", params)]
#[belongs_to(parent: XfSParent, foreign_key = parent_code, nested)]
pub struct XfSKid {
    #[primary_key]
    pub code: String,
    pub name: Option<String>,
    pub parent_code: Option<String>,
}
crate::ser_model!(XfSKid);
