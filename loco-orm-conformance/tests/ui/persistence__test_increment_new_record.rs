// persistence_test.rb:364 `Topic.new.increment!(:replies_count)` raises `ActiveRecordError` (cannot
// update a new record) without a query. A record not yet created is a `NewTopic` builder: it has no
// `change()` to build an update from.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub replies_count: Option<i32>,
}

async fn bump(db: &Db) -> Result<Topic> {
    Topic::new().change().replies_count(Topic::replies_count + 1).update(db).await
}

fn main() {}
// probe-expects: E0599
