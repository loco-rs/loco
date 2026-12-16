//! Unit C3 (D183): models of the `calculations_test` remainder.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Developer` with `has_many :audit_logs` (`developer.rb`).
#[model(table_name = "developers")]
#[has_many(audit_logs: AuditLog, foreign_key = developer_id)]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
}
crate::ser_model!(Developer);

/// `AuditLog`: `belongs_to :developer`.
#[model(table_name = "audit_logs")]
#[belongs_to(developer: Developer)]
pub struct AuditLog {
    pub id: Id<AuditLog>,
    pub message: String,
    pub developer_id: Id<Developer>,
}
crate::ser_model!(AuditLog);

/// `ShipPart` with `has_many :trinkets, class_name: "Treasure", as: :looter` (`ship_part.rb`).
#[model(table_name = "ship_parts")]
#[has_many(trinkets: Trinket, as = looter)]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    pub name: Option<String>,
}
crate::ser_model!(ShipPart);

/// `Treasure` as a trinket: `belongs_to :looter, polymorphic: true`, closed over `ShipPart`.
#[model(table_name = "treasures")]
pub struct Trinket {
    pub id: Id<Trinket>,
    pub name: Option<String>,
    #[polymorphic(ShipPart)]
    pub looter: TrinketLooter,
}
crate::ser_model!(Trinket);

/// `Company` with `has_many :contracts` and `has_many :comments, foreign_key: "company"`.
#[model(table_name = "companies")]
#[has_many(contracts: ContractRow, foreign_key = company_id)]
#[has_many(comments: CompanyComment, foreign_key = company)]
pub struct CompanyRow {
    pub id: Id<CompanyRow>,
    #[column(default)]
    pub rating: Option<i64>,
}
crate::ser_model!(CompanyRow);

/// `Contract`, read through `company_id`.
#[model(table_name = "contracts")]
pub struct ContractRow {
    pub id: Id<ContractRow>,
    pub company_id: Option<Id<CompanyRow>>,
}
crate::ser_model!(ContractRow);

/// `Comment` seen from a company (`comments.company`).
#[model(table_name = "comments")]
pub struct CompanyComment {
    pub id: Id<CompanyComment>,
    pub company: Option<Id<CompanyRow>>,
}
crate::ser_model!(CompanyComment);

loco_orm::alias!(
    /// The `topic` table of `Reply.includes(:topic)`: a second name for `topics`.
    pub ParentTopic = crate::ar::assoc::p3b::Topic as "topics_replies"
);
