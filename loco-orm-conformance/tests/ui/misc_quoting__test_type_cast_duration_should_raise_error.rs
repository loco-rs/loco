// quoting_test.rb:248 `type_cast(1.hour)` raises `TypeError: can't cast ActiveSupport::Duration`.
// A duration is not a column value: assigning one to a changeset does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn write(topic: Topic, db: &Db) -> Result<Topic> {
    let one_hour = std::time::Duration::from_secs(3600);
    topic.change().set(Topic::title, one_hour).update().on(db).await
}

fn main() {}
