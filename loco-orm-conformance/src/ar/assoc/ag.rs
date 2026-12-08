//! Unit AG (D392): models of the association write rows (`restrict_with_error`).
#![allow(missing_docs)]

use super::e3::EAccount;
use super::f2::RestrictedChild;
use loco_orm::prelude::*;

/// `RestrictedWithErrorFirm` (`company.rb`): `has_many :companies, foreign_key: "client_of",
/// dependent: :restrict_with_error`.
#[model(table = "companies")]
#[has_many(companies: RestrictedChild, foreign_key = client_of, dependent = restrict_with_error)]
pub struct AgRestrictedErrorMany {
    pub id: Id<AgRestrictedErrorMany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(AgRestrictedErrorMany);

/// `RestrictedWithErrorFirm` (`company.rb`): `has_one :account, foreign_key: "firm_id",
/// dependent: :restrict_with_error`.
#[model(table = "companies")]
#[has_one(account: EAccount, foreign_key = firm_id, dependent = restrict_with_error)]
pub struct AgRestrictedErrorOne {
    pub id: Id<AgRestrictedErrorOne>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(AgRestrictedErrorOne);
