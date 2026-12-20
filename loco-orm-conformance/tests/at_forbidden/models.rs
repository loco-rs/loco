//! Models private to this binary: `ShipPart` as `forbidden_attributes_protection_test.rb` uses it
//! (`accepts_nested_attributes_for :ship, :trinkets`).
#![allow(missing_docs)]
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "the #[model] params struct derives PartialEq over all-Eq fields; test code"
)]

use loco_orm_conformance::prelude::*;

#[model(table_name = "ships", params)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(Ship);

#[model(table_name = "ship_parts", params)]
#[belongs_to(ship: Ship, nested)]
#[has_many(trinkets: Trinket, as = looter, nested)]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    pub name: Option<String>,
    pub ship_id: Option<Id<Ship>>,
}
loco_orm_conformance::ser_model!(ShipPart);

#[model(table_name = "treasures", params)]
pub struct Trinket {
    pub id: Id<Trinket>,
    pub name: Option<String>,
    #[polymorphic(ShipPart)]
    pub looter: TrinketLooter,
}
loco_orm_conformance::ser_model!(Trinket);

/// `Admin::Account.filter_attributes = []` (`filter_attributes_test.rb:80`): the model's own, empty list
/// replaces the process-wide default for this model only.
#[model(table_name = "admin_accounts", filter_attributes = [])]
pub struct UnfilteredAccount {
    pub id: Id<UnfilteredAccount>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(UnfilteredAccount);

/// `Admin::Account` with `filter_attributes` on (bare: the process-wide default,
/// `loco_orm::filter::set_default`). The option is opt-in: a model without it keeps the derived `Debug`.
#[model(table_name = "admin_accounts", filter_attributes)]
pub struct FilteredAccount {
    pub id: Id<FilteredAccount>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(FilteredAccount);

/// `Admin::User` with `filter_attributes` on.
#[model(table_name = "admin_users", filter_attributes)]
pub struct FilteredUser {
    pub id: Id<FilteredUser>,
    pub name: Option<String>,
    #[column(max_len = 1024)]
    pub settings: Option<String>,
    #[column(max_len = 1024)]
    pub parent: Option<String>,
    #[column(max_len = 1024)]
    pub spouse: Option<String>,
    #[column(max_len = 1024)]
    pub configs: Option<String>,
    #[column(max_len = 1024, default)]
    pub preferences: Option<String>,
    #[column(max_len = 1024)]
    pub json_data: Option<String>,
    #[column(max_len = 1024, default)]
    pub json_data_empty: Option<String>,
    pub params: Option<String>,
    pub account_id: Option<i64>,
    pub json_options: Option<Json<serde_json::Value>>,
}
loco_orm_conformance::ser_model!(FilteredUser);

/// `User` with `filter_attributes` on.
#[model(table_name = "users", filter_attributes)]
pub struct FilteredAuthUser {
    pub id: Id<FilteredAuthUser>,
    pub token: Option<String>,
    pub auth_token: Option<String>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(FilteredAuthUser);
