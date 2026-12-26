// enum_test.rb:884 `enum :status, [:proposed, :written, :published], _scopes: ..` raises `ArgumentError` ("invalid option(s):
// :_scopes"). `on(..)` names the options it takes and refuses `_scopes`.

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status, _scopes = false))]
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
