// attribute_methods_test.rb:1306 `super` reaches a predicate generated on the fly.
// There is no `method_missing` and no `super`: predicates are compiled.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.method_missing("title?");
}

fn main() {}
// probe-expects: E0599
