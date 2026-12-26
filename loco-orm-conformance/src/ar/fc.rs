//! Unit FC (D198): models of the `finder_test` / `calculations_test` remainder.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Company` with `has_many :contracts` and the two columns `pluck(:name, :developer_id)` reads.
#[model(table_name = "companies")]
#[has_many(contracts: FcContract, foreign_key = company_id)]
pub struct FcCompany {
    pub id: Id<FcCompany>,
    pub name: Option<String>,
    #[column(default)]
    pub rating: Option<i64>,
}
crate::ser_model!(FcCompany);

/// `Contract`: `belongs_to :company`, `belongs_to :developer` (the plain key).
#[model(table_name = "contracts")]
pub struct FcContract {
    pub id: Id<FcContract>,
    pub developer_id: Option<i64>,
    pub company_id: Option<Id<FcCompany>>,
}
crate::ser_model!(FcContract);
