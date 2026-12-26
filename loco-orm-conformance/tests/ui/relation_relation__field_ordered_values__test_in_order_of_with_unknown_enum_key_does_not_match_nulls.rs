// relation/field_ordered_values_test.rb:142 `Book.in_order_of(:nullable_status, [:married, :bogus, :single])`. An enum column is ordered by values of its enum
// type; a key is a text, and a text is not a value of the enum, known key or not.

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

#[db_enum(int)]
pub enum Status {
    Single = 0,
    Married = 1,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub nullable_status: Option<Status>,
}

fn order() -> Query<Book> {
    Book::query().in_order_of(Book::nullable_status, ["married", "bogus", "single"])
}

fn main() {}
