// persistence_test.rb:359 `topic.increment!` with no attribute raises `ArgumentError`. An
// increment is `change().replies_count(Topic::replies_count + n)`: the setter takes its value,
// so a call with no argument does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub replies_count: Option<i32>,
}

async fn bump(topic: Topic, db: &Db) -> Result<Topic> {
    topic.change().set(Topic::replies_count).update().on(db).await
}

fn main() {}
