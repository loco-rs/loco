//! Unit A2: the autosave fixture models (D114): `pirates`, `ships`, `birds`, `ship_parts`,
//! `parrots` with the relation options Rails' fixtures declare (`accepts_nested_attributes_for`
//! turns `autosave` on for `ship`, `birds`, `parts`), and `companies` / `accounts` for the
//! default (no `autosave`) `has_one`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Pirate`: `has_one :ship` (autosave through nested attributes), `has_one :non_validated_ship`
/// (plain), `has_many :birds` (autosave), `belongs_to :parrot, validate: true`.
#[model(table_name = "pirates")]
#[has_one(ship: Ship, foreign_key = pirate_id, autosave)]
#[has_one(non_validated_ship: Ship, foreign_key = pirate_id)]
#[has_one(manual_ship: Ship, foreign_key = pirate_id, autosave = false)]
#[has_many(birds: Bird, foreign_key = pirate_id, autosave)]
#[has_many(plain_birds: Bird, foreign_key = pirate_id)]
#[has_many(unvalidated_birds: Bird, foreign_key = pirate_id, autosave, validate = false)]
#[has_many(manual_birds: Bird, foreign_key = pirate_id, autosave = false)]
#[belongs_to(parrot: Parrot, foreign_key = parrot_id, validate)]
#[belongs_to(non_validated_parrot: Parrot, foreign_key = non_validated_parrot_id)]
pub struct Pirate {
    pub id: Id<Pirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub parrot_id: Option<Id<Parrot>>,
    pub non_validated_parrot_id: Option<Id<Parrot>>,
}
crate::ser_model!(Pirate);

/// `Ship`: `validates_presence_of :name`; `has_many :parts` and `belongs_to :pirate` autosave.
#[model(table_name = "ships")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id, autosave)]
#[has_many(parts: ShipPart, foreign_key = ship_id, autosave)]
#[has_many(plain_parts: ShipPart, foreign_key = ship_id)]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Ship);

/// `Bird`: `validates_presence_of :name`, `belongs_to :pirate` (autosave).
#[model(table_name = "birds")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id, autosave)]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Bird);

#[model(table_name = "ship_parts")]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    #[validate(presence)]
    pub name: Option<String>,
    pub ship_id: Option<Id<Ship>>,
}
crate::ser_model!(ShipPart);

#[model(table_name = "parrots")]
pub struct Parrot {
    pub id: Id<Parrot>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Parrot);

/// `Firm` for the default `has_one` rows: `has_one :account` (no options), `has_one
/// :unvalidated_account, validate: false`, both over `accounts.firm_id`.
#[model(table_name = "companies")]
#[has_one(account: Account, foreign_key = firm_id, validate)]
#[has_one(plain_account: Account, foreign_key = firm_id)]
#[has_one(unvalidated_account: Account, foreign_key = firm_id, validate = false)]
#[has_one(account_using_primary_key: Account, foreign_key = firm_id, primary_key = firm_id)]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub firm_id: Option<i64>,
}
crate::ser_model!(Firm);

/// `Account`: `credit_limit` must be present (`check_empty_credit_limit`).
#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    #[validate(presence)]
    pub credit_limit: Option<i32>,
}
crate::ser_model!(Account);
