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
    pub age: Option<i64>,
}
crate::ser_model!(User);

/// Arel's `products`.
///
/// `tags` (`TEXT ARRAY`) is in the schema but not here yet: loco-orm has no
/// array column type (D74.3, unit Q). Until then `Product`'s column list is not
/// the whole table, so a `*` row on `products` does not match.
#[model(table = "products")]
pub struct Product {
    pub id: Id<Product>,
    #[column(decimal(10, 2))]
    pub price: Option<Decimal>,
}
crate::ser_model!(Product);

/// `comments`: the WITH rows of `select_manager_test.rb` (not in `FakeRecord`).
#[model(table = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub parent_id: Option<i64>,
    pub author_id: Option<i64>,
}
crate::ser_model!(Comment);

/// `bar`: the CTE rows of `to_sql_test.rb` (not in `FakeRecord`).
#[model(table = "bar")]
pub struct Bar {
    pub id: Id<Bar>,
    pub score: Option<i64>,
}
crate::ser_model!(Bar);
