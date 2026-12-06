//! Unit Q5 (D172): models of the finder / calculations remainder.
#![allow(missing_docs)]

use super::t3::{as_class, topic_row, yaml_scalar, Topic};
use crate::ser::Ser;
use loco_orm::prelude::*;
use loco_orm::Model;
use serde_json::Value;

topic_row! {
    /// `Topic.implicit_order_column = "title"`, as a whole record (`serialize :content` read as text).
    #[model(table = "topics", implicit_order = [title])]
    TopicByTitle, Option<String>
}

/// `Company` with `has_many :contracts`, whose `developer_id` is a plain integer column
/// (a key is not summable: `Id<_>` has no `sum`).
#[model(table = "companies")]
#[has_many(contracts: ContractN, foreign_key = company_id)]
pub struct CompanyN {
    pub id: Id<CompanyN>,
    pub name: Option<String>,
}
crate::ser_model!(CompanyN);

/// `Contract` with a numeric `developer_id`.
#[model(table = "contracts")]
#[belongs_to(company: CompanyN)]
pub struct ContractN {
    pub id: Id<ContractN>,
    pub company_id: Option<Id<CompanyN>>,
    pub developer_id: Option<i64>,
}
crate::ser_model!(ContractN);
