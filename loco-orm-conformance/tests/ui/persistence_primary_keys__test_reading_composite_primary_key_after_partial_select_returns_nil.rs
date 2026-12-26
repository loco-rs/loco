// primary_keys_test.rb:426 `Cpk::Book.select(:title).first.author_id` is nil after a partial
// select. A typed `select` yields the selected column only, so the key columns are not fields of
// what the query returns; the port reads them as nil through `select_partial`.

use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: Option<String>,
}

async fn partial(db: &Db) -> Result<i64> {
    let titles: Vec<Option<String>> = Book::query().select(Book::title).all().on(db).await?;
    Ok(titles[0].author_id)
}

fn main() {}
