// attribute_methods_test.rb:1053 `privatize("title?")`: a private predicate raises `NoMethodError`.
// A model has no generated `title?` predicate to make private.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    let _ = topic.title_predicate();
}

fn main() {}
// probe-expects: E0599
