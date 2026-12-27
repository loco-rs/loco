// attribute_methods_test.rb:531 `def title; super.upcase; end`: an override of a generated reader calls `super`.
// A model has no generated reader to override and call with `super`: a column is a field.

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
