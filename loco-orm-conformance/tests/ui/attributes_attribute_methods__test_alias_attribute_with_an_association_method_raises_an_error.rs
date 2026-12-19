// attribute_methods_test.rb:1585 `alias_attribute :written_by, :author` (an association) raises
// `ArgumentError` ("`author` is not an attribute"). An alias is a const of a column's type; a
// relation is a value of another type, so it does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: Option<String>,
}

#[model(table_name = "books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
}

impl Book {
    pub const written_by: book::author_id = Book::author;
}

fn main() {}
