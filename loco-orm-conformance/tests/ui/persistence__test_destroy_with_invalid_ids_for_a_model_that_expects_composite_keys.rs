// persistence_test.rb:427 `Cpk::Book.destroy(ids)` with the first part of each composite id raises
// `RecordNotFound`. The key of a composite model is the tuple of its columns: a list of lone integers
// is not a list of keys, so the call does not compile.

use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: Option<String>,
}

async fn destroy(db: &Db) -> Result<u64> {
    Book::find_many([1_i64, 2_i64]).on(db).await.map(|rows| rows.len() as u64)
}

fn main() {}
