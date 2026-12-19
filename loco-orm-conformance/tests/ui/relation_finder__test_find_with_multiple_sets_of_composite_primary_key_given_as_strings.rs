// finder_test.rb:2103 `Cpk::Book.find(string_ids)` casts each `["1", "2"]` to the composite key. A composite key is the tuple of its
// columns' types, so string parts do not type-check.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: Option<String>,
}

async fn find(db: &Db) -> Result<Vec<Book>> {
    Book::find_many([("1", "2")]).on(db).await
}

fn main() {}
