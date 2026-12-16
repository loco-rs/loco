// attribute_methods_test.rb:512 `def title=(v); super(v + "!"); end`: an override of a generated writer calls the generated one with `super`.
// A model has no generated writer to override and call with `super`: assignment is a typed setter on the draft or a field.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.super_write_attribute("title", "x");
}

fn main() {}
// probe-expects: E0599
