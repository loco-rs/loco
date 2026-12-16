// attribute_methods_test.rb:1442 the same, with the override in an included module.
// There is no override of an attribute method, so an alias cannot be redirected by one.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.super_title();
}

fn main() {}
// probe-expects: E0599
