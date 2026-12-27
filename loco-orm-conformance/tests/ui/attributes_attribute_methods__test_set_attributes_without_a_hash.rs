// attribute_methods_test.rb:220 `topic.attributes = ""` raises `ArgumentError` ("you must pass a
// hash"). Attributes are assigned through typed create shapes, so a string where a shape is
// expected does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn assign(db: &Db) -> Result<Vec<Topic>> {
    Topic::query().create_all([""]).on(db).await
}

fn main() {}
