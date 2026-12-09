//! Unit SX (D535-D539): through-link conditions, inverse over a through, default-scope includes.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;

/// `SpecialDeveloper` (`developers`).
#[model(table = "developers")]
pub struct SxSpecialDeveloper {
    pub id: Id<SxSpecialDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(SxSpecialDeveloper);

/// `SpecialContract` (`contracts`): `belongs_to :company`, `belongs_to :special_developer`.
#[model(table = "contracts")]
#[belongs_to(special_developer: SxSpecialDeveloper, foreign_key = developer_id)]
#[belongs_to(company: SxCompany)]
pub struct SxSpecialContract {
    pub id: Id<SxSpecialContract>,
    pub developer_id: Option<Id<SxSpecialDeveloper>>,
    pub company_id: Option<Id<SxCompany>>,
}
crate::ser_model!(SxSpecialContract);

/// `Company`: `has_many :special_contracts` (the developer's id is present), `has_many
/// :special_developers, through: :special_contracts`.
#[model(table = "companies")]
#[has_many(special_contracts: SxSpecialContract, foreign_key = company_id)]
#[has_many(special_developers: SxSpecialDeveloper, through = special_contracts, source = special_developer,
    scope = |q| q.filter(SxSpecialDeveloper::id.is_not_null()))]
pub struct SxCompany {
    pub id: Id<SxCompany>,
    pub name: Option<String>,
}
crate::ser_model!(SxCompany);

/// `Firm` (`companies`): `has_one :lead_developer, class_name: "Developer"`, `has_many :projects`.
#[model(table = "companies")]
#[has_one(lead_developer: SxLeadDeveloper, foreign_key = firm_id)]
#[has_many(projects: SxProject, foreign_key = firm_id)]
pub struct SxFirm {
    pub id: Id<SxFirm>,
    pub name: Option<String>,
}
crate::ser_model!(SxFirm);

/// `Developer`: `has_many :contracted_projects, class_name: "Project"` (the inverse of
/// `Project#lead_developer`).
#[model(table = "developers")]
#[has_many(contracted_projects: SxProject, foreign_key = firm_id)]
pub struct SxLeadDeveloper {
    pub id: Id<SxLeadDeveloper>,
    pub name: Option<String>,
    pub firm_id: Option<Id<SxFirm>>,
}
crate::ser_model!(SxLeadDeveloper);

/// `Project`: `belongs_to :firm`, `has_one :lead_developer, through: :firm, inverse_of:
/// :contracted_projects`.
#[model(table = "projects")]
#[belongs_to(firm: SxFirm)]
#[has_one(lead_developer: SxLeadDeveloper, through = firm, source = lead_developer, inverse_of = contracted_projects)]
pub struct SxProject {
    pub id: Id<SxProject>,
    pub name: Option<String>,
    pub firm_id: Option<Id<SxFirm>>,
}
crate::ser_model!(SxProject);
