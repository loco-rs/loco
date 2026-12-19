// finder_test.rb:694 `Topic.find("9999999999999999999999999999999")` raises `RecordNotFound` without a query. An id is an `i64`; a literal
// beyond its range is rejected by rustc.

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

async fn find(db: &Db) -> Result<Topic> {
    Topic::find(Id::new(9999999999999999999999999999999)).on(db).await
}

fn main() {}
