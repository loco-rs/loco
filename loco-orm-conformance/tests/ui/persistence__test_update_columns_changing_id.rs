// persistence_test.rb:1408 `topic.update_columns(id: 123)` changes the primary key: the key is not a
// column of the changeset, so there is no `id` setter to call.

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn f(topic: Topic, db: &Db) {
    let _ = topic.change().id(Id::new(123)).update_columns(db).await;
}

fn main() {}
// probe-expects: E0599
