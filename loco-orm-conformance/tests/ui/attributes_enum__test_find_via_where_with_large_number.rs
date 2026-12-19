// enum_test.rb:139 `Book.where(status: [2, 9223372036854775808])` finds the book whose status is 2;
// Rails drops the value its integer type cannot hold. An int enum stores an `i32`, so a value
// beyond the range cannot be written as a variant's value: rustc rejects the literal.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 9223372036854775808,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    pub status: Option<BStatus>,
}

fn main() {}

