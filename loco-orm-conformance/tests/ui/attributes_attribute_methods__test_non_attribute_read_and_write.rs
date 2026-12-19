// attribute_methods_test.rb:679-680 `topic.mumbo` and `topic.mumbo = 5` raise `NoMethodError`.
// A record is a struct with one field per column: a name that is not a column is no field.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn read(topic: &Topic) -> i32 {
    topic.mumbo
}

fn main() {}
