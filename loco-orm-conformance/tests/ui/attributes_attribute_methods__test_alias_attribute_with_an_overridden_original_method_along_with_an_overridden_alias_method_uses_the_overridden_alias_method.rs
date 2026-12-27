// attribute_methods_test.rb:1474 an alias method is overridden along with the original.
// There is no override of an alias: it is a second name for the column.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    let _ = topic.super_alias();
}

fn main() {}
// probe-expects: E0599
