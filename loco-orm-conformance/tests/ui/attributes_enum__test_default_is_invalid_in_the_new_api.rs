// enum_test.rb:851 `enum :status, [:proposed, :written, :published], _default: ..` raises `ArgumentError` ("invalid option(s):
// :_default"). `on(..)` names the options it takes and refuses `_default`.

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status, _default = "published"))]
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
