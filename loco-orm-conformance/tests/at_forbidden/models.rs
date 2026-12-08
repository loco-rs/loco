//! Models private to this binary: `ShipPart` as `forbidden_attributes_protection_test.rb` uses it
//! (`accepts_nested_attributes_for :ship, :trinkets`).
#![allow(missing_docs)]

use loco_orm_conformance::prelude::*;

#[model(table = "ships", params)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(Ship);

#[model(table = "ship_parts", params)]
#[belongs_to(ship: Ship, nested)]
#[has_many(trinkets: Trinket, as = looter, nested)]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    pub name: Option<String>,
    pub ship_id: Option<Id<Ship>>,
}
loco_orm_conformance::ser_model!(ShipPart);

#[model(table = "treasures", params)]
pub struct Trinket {
    pub id: Id<Trinket>,
    pub name: Option<String>,
    #[morph_to(ShipPart)]
    pub looter: TrinketLooter,
}
loco_orm_conformance::ser_model!(Trinket);

/// `Admin::Account` with `Admin::Account.filter_attributes = []`: a model's own setting replaces
/// the default, so this model over `admin_accounts` is never filtered.
#[model(table = "admin_accounts", filter_attributes = [])]
pub struct OpenAccount {
    pub id: Id<OpenAccount>,
    pub name: Option<String>,
}

/// `User.filter_attributes = ["auth"]` over `users`: a partial match on the column name.
#[model(
    table = "users",
    filter_attributes = [AttrFilter::name_contains("auth")]
)]
pub struct AuthUser {
    pub id: Id<AuthUser>,
    pub token: Option<String>,
    pub auth_token: Option<String>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
}
