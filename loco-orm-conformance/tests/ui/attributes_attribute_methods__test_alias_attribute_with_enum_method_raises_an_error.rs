// attribute_methods_test.rb:1548 `alias_attribute :is_pending?, :pending?` (an enum's predicate) raises `ArgumentError`
// ("`pending?` is not an attribute"). An alias names a field of the model; the predicate is a method.
use loco_orm::prelude::*;

#[db_enum(on(Book::status))]
pub enum Status {
    #[stored("0")]
    Pending,
    #[stored("1")]
    Completed,
}

#[model(table_name = "books", alias_attribute(waiting = "is_pending"))]
pub struct Book {
    pub id: Id<Book>,
    #[column(default)]
    pub status: Option<Status>,
}

fn main() {}
