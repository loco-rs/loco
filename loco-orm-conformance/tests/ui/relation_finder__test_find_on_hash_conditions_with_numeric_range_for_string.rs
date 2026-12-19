// finder_test.rb:1457 `Topic.where(title: 10..2)` casts the range ends to strings. The bounds of a `between` are the column's own
// type, so integers on a string column do not type-check.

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

async fn range(db: &Db) -> Result<Vec<Topic>> {
    Topic::filter(Topic::title.between(10, 2)).all().on(db).await
}

fn main() {}
