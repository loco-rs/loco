// primary_keys_test.rb:455 `book.id = [42, nil]` leaves a composite id with a nil part (`id?` is
// false). Each part of a composite key is its column's own type, so a nil part does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: Option<String>,
}

async fn find(db: &Db) -> Result<Book> {
    Book::find((42, None::<i64>)).on(db).await
}

fn main() {}
