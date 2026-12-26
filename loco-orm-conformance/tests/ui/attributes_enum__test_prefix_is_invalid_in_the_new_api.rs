// enum_test.rb:862 `enum :status, [:proposed, :written, :published], _prefix: ..` raises `ArgumentError` ("invalid option(s):
// :_prefix"). `on(..)` names the options it takes and refuses `_prefix`.

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status, _prefix = true))]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub status: Option<BStatus>,
}

fn main() {}
