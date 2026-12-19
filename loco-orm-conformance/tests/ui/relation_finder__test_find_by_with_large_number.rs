// finder_test.rb:700 `Topic.find_by(id: "9999999999999999999999999999999")` answers nil without a query. An id is an `i64`; a literal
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

async fn find_by(db: &Db) -> Result<Option<Topic>> {
    Topic::find_by(Topic::id.eq(Id::new(9999999999999999999999999999999))).on(db).await
}

fn main() {}
