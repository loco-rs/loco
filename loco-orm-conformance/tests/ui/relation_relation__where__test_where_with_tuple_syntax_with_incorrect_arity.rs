// relation/where_test.rb:119 `Cpk::Book.where([:one, :two, :three] => [1, 2, 3])` raises `ArgumentError` ("Expected corresponding value to be an
// Array"). A tuple of columns takes tuples of the same arity, so a lone value does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: Option<String>,
}

fn tuple() -> Query<Book> {
    Book::filter((Book::author_id, Book::id).in_list([1]))
}

fn main() {}
