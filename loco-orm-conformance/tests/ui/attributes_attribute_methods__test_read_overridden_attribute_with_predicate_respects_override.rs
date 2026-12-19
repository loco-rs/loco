// attribute_methods_test.rb:551 `def title?; false; end`: an override of a generated predicate is respected.
// A model has no generated predicates to override.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.super_title_predicate();
}

fn main() {}
// probe-expects: E0599
