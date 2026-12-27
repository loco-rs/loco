// attribute_methods_test.rb:1575 `alias_attribute :written_by, :author` (an association) raises `ArgumentError` ("`author` is not
// an attribute"). An alias names a field of the model; a relation is not one.
use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "books", alias_attribute(written_by = "author"))]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
}

fn main() {}
