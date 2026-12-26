// enum_test.rb:895 `enum :status, [:proposed, :written, :published], _instance_methods: ..` raises `ArgumentError` ("invalid option(s):
// :_instance_methods"). `on(..)` names the options it takes and refuses `_instance_methods`.

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status, _instance_methods = false))]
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
