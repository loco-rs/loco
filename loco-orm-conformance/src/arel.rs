//! Models for Arel's `FakeRecord` tables (`src/arel_schema.sql`). Arel tests build
//! queries on `Table.new(:users)`; their ports use these models and compare the
//! captured SQL with the recorded `to_sql`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// Arel's `users`.
#[model(table = "users")]
pub struct User {
    pub id: Id<User>,
    #[column(max_len = 255)]
    pub name: Option<String>,
    #[column(name = "bool")]
    pub bool_: Option<bool>,
    #[timestamp(none)]
    pub created_at: Option<Date>,
    pub karma: Option<i64>,
    #[column(decimal(10, 2))]
    pub income: Option<Decimal>,
    #[column(max_len = 255)]
    pub first_name: Option<String>,
    #[column(max_len = 255)]
    pub last_name: Option<String>,
}
crate::ser_model!(User);

/// Arel's `products`.
#[model(table = "products")]
pub struct Product {
    pub id: Id<Product>,
    #[column(decimal(10, 2))]
    pub price: Option<Decimal>,
}
crate::ser_model!(Product);
