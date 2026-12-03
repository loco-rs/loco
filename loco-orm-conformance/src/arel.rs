//! Models for Arel's `FakeRecord` tables (`src/arel_schema.sql`). Arel tests build
//! queries on `Table.new(:users)`; their ports use these models and compare the
//! captured SQL with the recorded `to_sql`.
#![allow(missing_docs)]

use crate::oracle::Dialect;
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
    pub tags: Option<Vec<String>>,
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

/// Arel's `users.name.matches(p)`: `ILIKE` on PostgreSQL, plain `LIKE` on SQLite
/// (where `LIKE` is already case-insensitive for ASCII and loco-orm's `ilike`
/// would render `LOWER(..) LIKE LOWER(..)`).
#[must_use]
pub fn name_matches(pattern: impl Into<LikePattern>) -> Cond<User> {
    match Dialect::current() {
        Dialect::Postgres => User::name.ilike(pattern),
        Dialect::Sqlite => User::name.like(pattern),
    }
}

/// Arel's `users.name.does_not_match(p)` (see [`name_matches`]).
#[must_use]
pub fn name_does_not_match(pattern: impl Into<LikePattern>) -> Cond<User> {
    match Dialect::current() {
        Dialect::Postgres => User::name.not_ilike(pattern),
        Dialect::Sqlite => User::name.not_like(pattern),
    }
}

// Shape model: nothing is stored in it; its columns are the names Arel's `year` /
// `foo` window rows use (D75 windows).

/// `users` with the `year` and `foo` columns Arel's window rows name (the
/// `FakeRecord` schema has neither, so those statements are only compiled).
#[model(table = "users")]
pub struct Windowed {
    pub id: Id<Windowed>,
    #[column(decimal(10, 2))]
    pub income: Option<Decimal>,
    pub year: Option<i64>,
    pub foo: Option<i64>,
}

crate::ser_model!(Windowed);

/// Shape model: the names Arel's `as("foo")` / `as("rich_users_count")` rows give
/// their expressions.
#[model(table = "users")]
pub struct Named {
    pub id: Id<Named>,
    pub foo: i64,
    pub rich_users_count: i64,
}

crate::ser_model!(Named);

/// Common table: `users_top` of `select_manager_test.rb` ("should support basic WITH").
#[model(table = "users_top")]
pub struct UsersTop {
    #[key]
    pub id: Id<User>,
}

crate::ser_model!(UsersTop);

/// Common table: `replies` of `select_manager_test.rb` ("should support WITH RECURSIVE").
#[model(table = "replies")]
pub struct Reply {
    #[key]
    pub id: Id<Comment>,
    pub parent_id: Option<i64>,
}

crate::ser_model!(Reply);

/// Common table: `expr1` of `to_sql_test.rb` ("handles Cte nodes"), every column of `bar`.
#[model(table = "expr1")]
pub struct Expr1 {
    #[key]
    pub id: Id<Bar>,
    pub score: Option<i64>,
}

crate::ser_model!(Expr1);

/// Common table: `foo` of `to_sql_test.rb` ("handles CTEs with no MATERIALIZED
/// modifier"), every column of `bar`.
#[model(table = "foo")]
pub struct Foo {
    #[key]
    pub id: Id<Bar>,
    pub score: Option<i64>,
}

crate::ser_model!(Foo);

alias!(
    /// Arel's `users.alias`: the second `users` of a self-join.
    pub Users2 = User as "users_2"
);

/// Shape model: the name `foo` that `manager.exists.as("foo")` gives its value.
#[model(table = "answers")]
pub struct Answer {
    #[key]
    pub id: Id<User>,
    pub foo: bool,
}

crate::ser_model!(Answer);

/// `currency_rates`: the other side of the `to_sql` multiplication row.
#[model(table = "currency_rates")]
pub struct Rate {
    pub id: Id<Rate>,
    pub product_id: Option<Id<Product>>,
    #[column(decimal(10, 2))]
    pub rate: Option<Decimal>,
}
crate::ser_model!(Rate);
