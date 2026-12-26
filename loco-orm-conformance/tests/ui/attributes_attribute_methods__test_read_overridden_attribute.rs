// attribute_methods_test.rb:545 `def title; "overridden"; end` then `read_attribute(:title)`.
// There is no `read_attribute` to read around an override, and no override of a field.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.super_read_attribute("title");
}

fn main() {}
// probe-expects: E0599
