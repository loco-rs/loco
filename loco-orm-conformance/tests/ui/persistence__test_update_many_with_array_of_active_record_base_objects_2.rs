// persistence_test.rb:242 `Topic.update!(Topic.first(2), content: "updated")` raises
// `ArgumentError` ("You are passing an array of ActiveRecord::Base instances to `update!`.
// Please pass the ids"). Finding many rows takes ids, not records.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub content: Option<String>,
}

async fn update(first_two: Vec<Topic>, db: &Db) -> Result<Vec<Topic>> {
    Topic::find_many(first_two).on(db).await
}

fn main() {}
