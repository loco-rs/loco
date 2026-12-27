// primary_keys_test.rb:433 `book.id = 1` on a composite-key model raises `TypeError` ("Expected
// value matching [author_id, id], got 1"). The key of a composite model is the tuple of its
// columns, so a lone integer does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: Option<String>,
}

async fn find(db: &Db) -> Result<Book> {
    Book::find(1).on(db).await
}

fn main() {}
