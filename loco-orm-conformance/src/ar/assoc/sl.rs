//! Models of the `strict_loading_test.rb` rows that read an association lazily on a strict record.
//!
//! Each carries Rails' own class name, because the message of `StrictLoadingViolationError` names the classes.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

macro_rules! developer {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            pub first_name: Option<String>,
            #[column(default)]
            pub salary: Option<i32>,
            pub firm_id: Option<i64>,
            pub mentor_id: Option<Id<Mentor>>,
            pub legacy_created_at: Option<NaiveDateTime>,
            pub legacy_updated_at: Option<NaiveDateTime>,
            pub legacy_created_on: Option<NaiveDateTime>,
            pub legacy_updated_on: Option<NaiveDateTime>,
        }
        crate::ser_model!($name);
    };
}

developer! {
    /// `Developer` (`developer.rb`) with the associations the test reads, the `strict_loading: true` ones among them.
    #[model(table_name = "developers")]
    #[belongs_to(mentor: Mentor, foreign_key = mentor_id)]
    #[belongs_to(strict_loading_mentor: Mentor, foreign_key = mentor_id, strict_loading)]
    #[has_one(ship: Ship, foreign_key = developer_id)]
    #[has_one(strict_loading_ship: Ship, foreign_key = developer_id, strict_loading)]
    #[has_many(audit_logs: AuditLog, foreign_key = developer_id)]
    #[has_many(strict_loading_opt_audit_logs: AuditLog, foreign_key = developer_id, strict_loading)]
    #[has_many(contracts: Contract, foreign_key = developer_id)]
    #[has_many(firms: Firm, through = contracts, source = firm)]
    #[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
    #[has_and_belongs_to_many(projects_extended_by_name: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
    #[has_and_belongs_to_many(strict_loading_projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id", strict_loading)]
    Developer
}

developer! {
    /// `Developer` inside `with_strict_loading_by_default(Developer)`.
    #[model(table_name = "developers", strict_loading_by_default)]
    #[belongs_to(mentor: Mentor, foreign_key = mentor_id)]
    #[has_one(ship: Ship, foreign_key = developer_id)]
    #[has_many(audit_logs: AuditLog, foreign_key = developer_id)]
    #[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
    StrictByDefault
}

/// `Mentor`.
#[model(table_name = "mentors")]
pub struct Mentor {
    pub id: Id<Mentor>,
    pub name: Option<String>,
}
crate::ser_model!(Mentor);

/// `AuditLog`.
#[model(table_name = "audit_logs")]
pub struct AuditLog {
    pub id: Id<AuditLog>,
    pub message: String,
    pub developer_id: i64,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(AuditLog);

/// `Firm`: `has_many :contracts, foreign_key: :company_id`.
#[model(table_name = "companies")]
#[has_many(contracts: Contract, foreign_key = company_id)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}
crate::ser_model!(Firm);

/// `Contract`: `belongs_to :developer`, `belongs_to :firm, foreign_key: :company_id`.
#[model(table_name = "contracts")]
#[belongs_to(firm: Firm, foreign_key = company_id)]
pub struct Contract {
    pub id: Id<Contract>,
    pub developer_id: Option<Id<Developer>>,
    pub company_id: Option<Id<Firm>>,
}
crate::ser_model!(Contract);

/// `Project`: `belongs_to :firm`.
#[model(table_name = "projects")]
#[belongs_to(firm: Firm, foreign_key = firm_id)]
pub struct Project {
    pub id: Id<Project>,
    pub name: Option<String>,
    pub firm_id: Option<Id<Firm>>,
}
crate::ser_model!(Project);

/// `Ship`: `has_many :parts`.
#[model(table_name = "ships")]
#[has_many(parts: ShipPart, foreign_key = ship_id)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub developer_id: Option<i64>,
}
crate::ser_model!(Ship);

/// `ShipPart`: `has_many :trinkets, class_name: "Treasure", as: :looter`.
#[model(table_name = "ship_parts")]
#[has_many(trinkets: Treasure, as = looter)]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    pub name: Option<String>,
    pub ship_id: Option<Id<Ship>>,
}
crate::ser_model!(ShipPart);

/// `Pirate`.
#[model(table_name = "pirates")]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
}
crate::ser_model!(Pirate);

/// `Treasure`: `belongs_to :looter, polymorphic: true`.
#[model(table_name = "treasures")]
pub struct Treasure {
    pub id: Id<Treasure>,
    pub name: Option<String>,
    #[polymorphic(Pirate, ShipPart)]
    pub looter: Looter,
}
crate::ser_model!(Treasure);

/// `StrictZine` (`strict_zine.rb`): `self.strict_loading_by_default = true`, `has_many :interests`.
#[model(table_name = "strict_zines", strict_loading_by_default)]
#[has_many(interests: Interest, foreign_key = zine_id)]
pub struct StrictZine {
    pub id: Id<StrictZine>,
    pub title: Option<String>,
}
crate::ser_model!(StrictZine);

/// `Interest`.
#[model(table_name = "interests")]
pub struct Interest {
    pub id: Id<Interest>,
    pub topic: Option<String>,
    pub zine_id: Option<Id<StrictZine>>,
}
crate::ser_model!(Interest);

/// A model that says nothing about strict loading (`model1` of `strict_loading_test.rb:152`).
#[model(table_name = "developers")]
pub struct Inherits {
    pub id: Id<Inherits>,
    pub name: Option<String>,
}
crate::ser_model!(Inherits);

/// `self.strict_loading_mode = :n_plus_one_only` alone (`strict_loading_test.rb:116`).
#[model(table_name = "developers", strict_loading_mode = "n_plus_one_only")]
pub struct ModeOnly {
    pub id: Id<ModeOnly>,
    pub name: Option<String>,
}
crate::ser_model!(ModeOnly);

/// `self.strict_loading_by_default = false` (`model2` of `strict_loading_test.rb:152`).
#[model(table_name = "developers", strict_loading_by_default = false)]
pub struct OptsOut {
    pub id: Id<OptsOut>,
    pub name: Option<String>,
}
crate::ser_model!(OptsOut);
