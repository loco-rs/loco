// persistence_test.rb:1338 `Topic.new.update_columns(approved: false)` raises `ActiveRecordError` (cannot
// update on a new record object). A record not yet created is a `NewTopic` builder: it has no
// `change()` to build an update from.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub approved: Option<bool>,
}

async fn write(db: &Db) -> Result<Topic> {
    Topic::new().change().approved(false).update(db).await
}

fn main() {}
// probe-expects: E0599
