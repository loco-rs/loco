// finder_test.rb:288 `Topic.exists?(false)` answers false without a query: a boolean is no condition.
// `filter` takes a condition built from a column, so a bare `false` is rejected by rustc.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub parent_id: Option<i32>,
}

async fn bad(db: &Db) -> Result<bool> {
    Topic::filter(false).exists().on(db).await
}

fn main() {}
