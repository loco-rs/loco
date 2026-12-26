// insert_all_test.rb `test_insert_all_has_many_through`: Rails raises `ArgumentError` ("Bulk insert or
// upsert is currently not supported for has_many through association"). A has-many-through
// proxy has no `insert_all`, so the call does not compile (D186).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::t4::{Book, Subscriber};

fn probe(book: &Book) {
    let _ = book.assoc(Book::subscribers).insert_all([Subscriber::new().set(Subscriber::nick, "Jimmy")]);
}

fn main() {}
// probe-expects: E0599
