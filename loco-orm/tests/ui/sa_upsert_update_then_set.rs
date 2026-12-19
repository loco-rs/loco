// insert_all_test.rb `test_upsert_all_passing_both_on_duplicate_and_update_only_will_raise_an_error`:
// `update_only:` is `update(cols)`, `on_duplicate:` is `set`; the pair is `ArgumentError`.

use loco_orm::prelude::*;

#[model(table_name = "sa_books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: String,
    pub isbn: String,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Book::upsert(Book::new().set(Book::name, "Perelandra").set(Book::isbn, "1974522598"))
        .on_conflict(Book::isbn)
        .update(Book::name)
        .set(Book::name, "x")
        .run(db)
        .await;
}

fn main() {}
