// has_many_associations_test.rb:3215 `has_many :books, trough: :users` raises `ArgumentError` ("Unknown key: :trough. Valid keys are: ..."). The `has_many` macro lists the options
// it knows and rejects any other.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(books: Book, trough = users)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
}

fn main() {}
