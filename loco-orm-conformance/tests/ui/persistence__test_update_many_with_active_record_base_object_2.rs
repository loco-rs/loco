// persistence_test.rb:231 `Topic.update!(Topic.first, "content" => "1 updated")` raises
// `ArgumentError` ("You are passing an instance of ActiveRecord::Base to `update!`. Please pass
// the id"). Finding the row to update takes an `Id<Topic>`, not a record.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub content: Option<String>,
}

async fn update(first: Topic, db: &Db) -> Result<Topic> {
    Topic::find(first).on(db).await?.change().set(Topic::content, "1 updated").update().on(db).await
}

fn main() {}
