// attribute_methods_test.rb:1614 `alias_attribute :print, :publish` with a `def publish` raises `ArgumentError` ("`publish` is not
// an attribute"). An alias names a field of the model; a method is not one.
use loco_orm::prelude::*;

#[model(table_name = "books", alias_attribute(print = "publish"))]
pub struct Book {
    pub id: Id<Book>,
    pub title: Option<String>,
}

impl Book {
    pub fn publish() -> &'static str {
        "Publishing!"
    }
}

fn main() {}
