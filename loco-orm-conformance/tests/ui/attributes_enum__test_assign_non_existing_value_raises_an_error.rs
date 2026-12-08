// enum_test.rb:309 `@book.status = :unknown` raises `ArgumentError` ("'unknown' is not a valid
// status"). The changeset setter takes the enum, so a name that is not one of its variants is a
// type error.

use loco_orm::prelude::*;

#[db_enum(int)]
pub enum BStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

#[model(table = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    pub status: Option<BStatus>,
}

fn main() {
    let _ = |book: Book| book.change().status("unknown");
}
