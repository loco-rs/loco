// transaction_callbacks_test.rb:804 `topic.destroy; topic.destroy` in one transaction runs
// `after_commit` once. `delete` takes the record by value, so a second delete of the same record
// does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

async fn twice(topic: Topic, db: &Db) -> Result<()> {
    db.transaction(async |tx| {
        topic.destroy().on(tx).await?;
        topic.destroy().on(tx).await
    })
    .await
}

fn main() {}
