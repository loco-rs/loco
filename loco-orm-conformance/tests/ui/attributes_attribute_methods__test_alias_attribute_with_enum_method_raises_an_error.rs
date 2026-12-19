// attribute_methods_test.rb:1562 `alias_attribute :is_pending?, :pending?` (an enum predicate)
// raises `ArgumentError` ("`pending?` is not an attribute"). An alias is a second const of a
// column's type; an enum's predicate is not a column, so there is nothing of that name to alias.

use loco_orm::prelude::*;

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub status: Option<String>,
}

impl Book {
    pub const is_pending: book::status = book::pending;
}

fn main() {}
// probe-expects: E0425
