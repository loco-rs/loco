// persistence_test.rb:1455 `topic.update(nil)` raises `ArgumentError`; `topic.update({})` does
// not. An update is `change()....update(db)`: the changes are setter calls, and `update` takes
// only the executor, so a nil attributes argument is an extra argument.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn update(topic: Topic, db: &Db) -> Result<Topic> {
    topic.change().update(None::<()>, db).await
}

fn main() {}
