// enum_test.rb:884 `enum :status, [..], _scopes = false` raises `ArgumentError` ("invalid option(s):
// :_scopes"). `#[db_enum]` has no such option, so no scope is generated on the model: `Book::proposed` is the missing item (a scope is a typed filter, `Book::filter(Book::status.eq(..))`).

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
    let _ = Book::proposed();
}

// probe-expects: E0599
