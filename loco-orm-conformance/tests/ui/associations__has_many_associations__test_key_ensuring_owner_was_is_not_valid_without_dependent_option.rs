// has_many_associations_test.rb:3205 `has_many :books, ensuring_owner_was: :destroyed?` raises `ArgumentError` ("Unknown key: :ensuring_owner_was"). The `has_many` macro lists the
// options it knows and rejects any other.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(books: Book, ensuring_owner_was = destroyed)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
}

fn main() {}
