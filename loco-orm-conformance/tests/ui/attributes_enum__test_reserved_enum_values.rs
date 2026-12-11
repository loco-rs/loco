// enum_test.rb:550 `enum :status_0, [:new]` raises `ArgumentError` ("You tried to define an enum named .. on the model
// .., but this will generate a class method \"new\", which is already defined by Active Record"). `#[db_enum(.., on(..))]`
// generates the scope `Book::new()` next to the model's own constructor: the duplicate definition does not compile.
// Names no method of the model uses (`valid`, `save`) are accepted (D3113).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status))]
pub enum Status {
    New = 0,
}

#[model(table = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub status: Option<Status>,
}

fn main() {}
// probe-expects: E0592
