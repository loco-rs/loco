// attribute_methods_test.rb:1622 `alias_attribute :print, :publish` with a hand-written
// `def publish` raises `ArgumentError` ("`publish` is not an attribute"). An alias is a const of a
// column's type; a function is not one, so it does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: Option<String>,
}

impl Book {
    pub fn publish() -> &'static str {
        "Publishing!"
    }

    pub const print: book::title = Book::publish;
}

fn main() {}
