// insert_all_test.rb `test_upsert_all_passing_both_on_duplicate_and_update_only_will_raise_an_error`:
// `upsert_all(.., on_duplicate: "NAME=values(name)", update_only: :name)` is an `ArgumentError`.
// `set` is `on_duplicate:` and `update(cols)` is `update_only:`: an upsert is in one state or the
// other, so the pair does not compile (D220).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::as_::Book;

async fn probe(db: &Db) {
    let _ = Book::upsert(Book::new().set(Book::author_id, 7).set(Book::name, "Perelandra").set(Book::isbn, "1974522598"))
        .on_conflict(Book::id)
        .update(Book::name)
        .set(Book::name, "x")
        .run(db)
        .await;
}

fn main() {}
