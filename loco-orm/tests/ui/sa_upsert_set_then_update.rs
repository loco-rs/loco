// The other order: `set` (`on_duplicate:`) then `update(cols)` (`update_only:`).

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
        .set(Book::name, "x")
        .update(Book::name)
        .run(db)
        .await;
}

fn main() {}
