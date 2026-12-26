// persistence_test.rb:779 `Topic.instantiate(topic.attributes.merge("does_not_exist" => "test"))`
// then a save: the extra attribute is ignored. A changeset has no setter for a name that is no
// column, so the extra attribute does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn save(topic: Topic, db: &Db) -> Result<Topic> {
    topic.change().set(Topic::title, "A New Topic").set(Topic::does_not_exist, "test").update().on(db).await
}

fn main() {}
// probe-expects: E0599
