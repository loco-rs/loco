// finder_test.rb:706 `Topic.find_by_id("9999999999999999999999999999999")` answers nil with no query. An id is an `i64`; a literal
// beyond its range is rejected by rustc (the same row as `find_by_with_large_number`).

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

async fn find(db: &Db) -> Result<Option<Topic>> {
    Topic::find_by(Topic::id.eq(Id::new(9999999999999999999999999999999))).on(db).await
}

fn main() {}
