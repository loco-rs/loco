// attribute_methods_test.rb:1481 the same, with the alias override in a parent class.
// There is no parent class and no override of an alias.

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
