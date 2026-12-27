// persistence_test.rb:374 `topic.destroy; topic.increment!(:replies_count)` raises
// `ActiveRecordError` (cannot update a destroyed record) without a query. `delete` takes the
// record by value, so using it afterwards does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub replies_count: Option<i32>,
}

async fn bump(topic: Topic, db: &Db) -> Result<Topic> {
    topic.destroy().on(db).await?;
    topic.change().set(Topic::replies_count, Topic::replies_count + 1).update().on(db).await
}

fn main() {}
