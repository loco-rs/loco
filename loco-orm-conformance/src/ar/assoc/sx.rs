//! Unit SX (D535-D539): through-link conditions, inverse over a through, default-scope includes.
#![allow(missing_docs)]

use super::n1::Category;
use chrono::NaiveDateTime;
use loco_orm::prelude::*;

/// `SpecialDeveloper` (`developers`).
#[model(table_name = "developers")]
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
#[model(table_name = "contracts")]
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
#[model(table_name = "companies")]
#[has_many(special_contracts: SxSpecialContract, foreign_key = company_id)]
#[has_many(special_developers: SxSpecialDeveloper, through = special_contracts, source = special_developer,
    scope = |q| q.filter(SxSpecialDeveloper::id.is_not_null()))]
pub struct SxCompany {
    pub id: Id<SxCompany>,
    pub name: Option<String>,
}
crate::ser_model!(SxCompany);

/// `Firm` (`companies`): `has_one :lead_developer, class_name: "Developer"`, `has_many :projects`.
#[model(table_name = "companies")]
#[has_one(lead_developer: SxLeadDeveloper, foreign_key = firm_id)]
#[has_many(projects: SxProject, foreign_key = firm_id)]
pub struct SxFirm {
    pub id: Id<SxFirm>,
    pub name: Option<String>,
}
crate::ser_model!(SxFirm);

/// `Developer`: `has_many :contracted_projects, class_name: "Project"` (the inverse of
/// `Project#lead_developer`).
#[model(table_name = "developers")]
#[has_many(contracted_projects: SxProject, foreign_key = firm_id)]
pub struct SxLeadDeveloper {
    pub id: Id<SxLeadDeveloper>,
    pub name: Option<String>,
    pub firm_id: Option<Id<SxFirm>>,
}
crate::ser_model!(SxLeadDeveloper);

/// `Project`: `belongs_to :firm`, `has_one :lead_developer, through: :firm, inverse_of:
/// :contracted_projects`.
#[model(table_name = "projects")]
#[belongs_to(firm: SxFirm)]
#[has_one(lead_developer: SxLeadDeveloper, through = firm, source = lead_developer, inverse_of = contracted_projects)]
pub struct SxProject {
    pub id: Id<SxProject>,
    pub name: Option<String>,
    pub firm_id: Option<Id<SxFirm>>,
}
crate::ser_model!(SxProject);

/// `Member` for `club_category` over a `Club` whose default scope is `includes(:category)`
/// (`nested_through_associations_test.rb:399`). `current_membership` is the `type = 1` link.
#[model(table_name = "members")]
#[has_one(current_membership: SxMembership, foreign_key = member_id, scope = |q| q.filter(SxMembership::type_.eq(1)))]
#[has_one(club: SxLoadedClub, through = current_membership, source = club)]
#[has_one(club_category: Category, through = club, source = category)]
pub struct SxMember {
    pub id: Id<SxMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}

/// `Membership`.
#[model(table_name = "memberships")]
#[belongs_to(club: SxLoadedClub)]
pub struct SxMembership {
    pub id: Id<SxMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<SxLoadedClub>>,
    pub member_id: Option<Id<SxMember>>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

/// `Club` with `default_scope { includes(:category) }` (D246 `default_load`).
#[model(table_name = "clubs", default_load = [category])]
#[belongs_to(category: Category, foreign_key = category_id)]
pub struct SxLoadedClub {
    pub id: Id<SxLoadedClub>,
    pub name: Option<String>,
    pub category_id: Option<Id<Category>>,
}
