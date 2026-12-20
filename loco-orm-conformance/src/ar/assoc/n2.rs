//! Unit N2: the nested-attributes fixture models (D124): `Pirate`, `Ship`, `ShipPart`, `Bird`,
//! `Human`, `Interest` with the `accepts_nested_attributes_for` options Rails' tests declare.
//!
//! Each variant a test re-declares (`allow_destroy: false`, `reject_if: proc { true }`,
//! `update_only`) is its own relation, since Rails re-declares it on the class mid-test.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `reject_if: proc { |attributes| true }`.
#[must_use]
pub const fn always<P>(_: &P) -> bool {
    true
}

/// `reject_if: ->(a) { a[:name] == "The Golden Hind" }`.
#[must_use]
pub fn golden_hind(ship: &ShipParams) -> bool {
    ship.name.as_ref().and_then(|n| n.as_deref()) == Some("The Golden Hind")
}

/// `reject_if: proc { |attributes| attributes[:name].blank? }`.
pub fn nameless_ship(ship: &ShipParams) -> bool {
    ship.name
        .as_ref()
        .and_then(|n| n.as_deref())
        .is_none_or(str::is_empty)
}

/// `reject_if: proc { |attributes| attributes[:id].blank? }`.
#[must_use]
pub const fn idless_ship(ship: &ShipParams) -> bool {
    ship.id.is_none()
}

/// `Pirate`: `has_one :ship`, `has_many :birds` with `allow_destroy` and `reject_if:
/// proc(&:empty?)`, and the variants of the tests.
#[model(table_name = "pirates", params)]
#[has_one(ship: Ship, foreign_key = pirate_id, nested(allow_destroy, reject_empty))]
#[has_one(update_only_ship: Ship, foreign_key = pirate_id, nested(update_only))]
#[has_one(update_only_ship_destroy: Ship, foreign_key = pirate_id, nested(update_only, allow_destroy))]
#[has_one(ship_keep: Ship, foreign_key = pirate_id, nested(reject_empty))]
#[has_one(ship_plain: Ship, foreign_key = pirate_id, nested)]
#[has_one(ship_rejected: Ship, foreign_key = pirate_id, nested(reject_if = always))]
#[has_one(ship_golden: Ship, foreign_key = pirate_id, nested(reject_if = golden_hind))]
#[has_one(ship_named: Ship, foreign_key = pirate_id, nested(reject_if = nameless_ship))]
#[has_one(ship_with_id: Ship, foreign_key = pirate_id, nested(reject_if = idless_ship))]
#[has_many(birds: Bird, foreign_key = pirate_id, nested(allow_destroy, reject_empty))]
#[has_many(birds_all_blank: Bird, foreign_key = pirate_id, nested(reject_all_blank))]
#[has_many(birds_limited: Bird, foreign_key = pirate_id, nested(limit = 2, allow_destroy, reject_empty))]
pub struct Pirate {
    pub id: Id<Pirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub parrot_id: Option<Id<Parrot>>,
    pub non_validated_parrot_id: Option<Id<Parrot>>,
    #[timestamp(none)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Pirate);

/// `Ship`: `belongs_to :pirate` and `:update_only_pirate`, `has_many :parts`; `name` is required.
#[model(table_name = "ships", params)]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id, nested(allow_destroy, reject_empty))]
#[belongs_to(pirate_keep: Pirate, foreign_key = pirate_id, nested(reject_empty))]
#[belongs_to(update_only_pirate: Pirate, foreign_key = update_only_pirate_id, nested(update_only))]
#[belongs_to(update_only_pirate_destroy: Pirate, foreign_key = update_only_pirate_id, nested(update_only, allow_destroy))]
#[has_many(parts: ShipPart, foreign_key = ship_id, nested(allow_destroy))]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<Id<Pirate>>,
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
}
crate::ser_model!(Ship);

/// `ShipPart`: `accepts_nested_attributes_for :ship`.
#[model(table_name = "ship_parts", params)]
#[belongs_to(ship: Ship, foreign_key = ship_id, nested)]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    #[validate(presence)]
    pub name: Option<String>,
    pub ship_id: Option<Id<Ship>>,
}
crate::ser_model!(ShipPart);

/// `Bird`: `accepts_nested_attributes_for :pirate`.
#[model(table_name = "birds", params)]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id, nested)]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Bird);

#[model(table_name = "parrots", params)]
pub struct Parrot {
    pub id: Id<Parrot>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Parrot);

/// `Human`: `accepts_nested_attributes_for :interests` with the options of each test.
#[model(table_name = "humans", params)]
#[has_many(interests: Interest, foreign_key = human_id, nested)]
#[has_many(interests_rejected: Interest, foreign_key = human_id, nested(reject_if = always))]
#[has_many(interests_rejected_destroy: Interest, foreign_key = human_id, nested(reject_if = always, allow_destroy))]
pub struct Human {
    pub id: Id<Human>,
    pub name: Option<String>,
}
crate::ser_model!(Human);

#[model(table_name = "interests", params)]
#[belongs_to(human: Human, foreign_key = human_id)]
pub struct Interest {
    pub id: Id<Interest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<Human>>,
}
crate::ser_model!(Interest);
