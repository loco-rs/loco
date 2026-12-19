// attribute_methods_test.rb:436-438 `topic.update_columns(no_column_exists: ..)`,
// `topic.update(no_column_exists: ..)` and `topic[:no_column_exists] = ..` raise
// `MissingAttributeError` / `UnknownAttributeError`. A changeset has one typed setter per column,
// so writing a column the model does not have is not a method.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn write(topic: Topic, db: &Db) -> Result<Topic> {
    topic.change().set(Topic::no_column_exists, "Hello!").update().on(db).await
}

fn main() {}
// probe-expects: E0599
