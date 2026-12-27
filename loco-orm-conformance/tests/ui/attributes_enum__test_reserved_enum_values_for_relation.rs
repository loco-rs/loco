// enum_test.rb:580 `enum :category, [:other, :records]` (and `to_ary`, `scope_for_create`) raises `ArgumentError` ("... will generate a class
// method \"records\", which is already defined by ActiveRecord::Relation"): a scope is a method of the model and of every relation over it, so
// `#[db_enum(.., on(..))]` refuses those value names at compile time (D3116).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::category_0))]
pub enum Category0 {
    Other0 = 0,
    Records = 1,
}

#[db_enum(int, on(Book::category_1))]
pub enum Category1 {
    Other1 = 0,
    ToAry = 1,
}

#[db_enum(int, on(Book::category_2))]
pub enum Category2 {
    Other2 = 0,
    ScopeForCreate = 1,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub category_0: Option<Category0>,
    #[column(default)]
    pub category_1: Option<Category1>,
    #[column(default)]
    pub category_2: Option<Category2>,
}

fn main() {}
