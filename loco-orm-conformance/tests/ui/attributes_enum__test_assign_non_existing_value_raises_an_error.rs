// enum_test.rb:309 `@book.status = :unknown` raises `ArgumentError` ("'unknown' is not a valid
// status"). The changeset setter takes the enum, so a variant that does not exist is the
// missing item: the enum's variants are closed.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    pub status: Option<BStatus>,
}

fn main() {
    let _ = |book: Book| book.change().set(Book::status, BStatus::Unknown);
}

// probe-expects: E0599
