// enum_test.rb:548 `enum :status_0, [:new]` (and `valid`, `save`, `id`, `public`, `private`, `protected`, `name`, `superclass`) raises
// `ArgumentError` ("You tried to define an enum named .. on the model .., but this will generate a class method \"new\", which is
// already defined by Active Record"). `#[db_enum(.., on(..))]` refuses the same value names at compile time, with that sentence (D3116).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status))]
pub enum Status {
    New = 0,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub status: Option<Status>,
}

fn main() {}
