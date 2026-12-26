// type/integer_test.rb `type.cast(model)` on an integer type raises: a record is not a number. An
// integer column's setter takes an integer; a record is a different type.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub replies_count: Option<i32>,
}

async fn bad(topic: Topic, other: Topic, db: &Db) -> Result<Topic> {
    topic.change().set(Topic::replies_count, other).update().on(db).await
}

fn main() {}
// probe-expects: E0277
