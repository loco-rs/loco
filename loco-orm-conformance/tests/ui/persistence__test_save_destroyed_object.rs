// persistence_test.rb:682 `topic.destroy!; topic.save!` raises `RecordNotSaved` ("Failed to save
// the record"). `delete` takes the record by value, so saving it afterwards does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn save(topic: Topic, db: &Db) -> Result<Topic> {
    topic.destroy().on(db).await?;
    topic.change().set(Topic::title, "New Topic").update().on(db).await
}

fn main() {}
