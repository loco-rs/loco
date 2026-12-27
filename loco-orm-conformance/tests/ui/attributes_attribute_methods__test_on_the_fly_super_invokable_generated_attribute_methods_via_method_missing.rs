// attribute_methods_test.rb:1295 `super` reaches a method generated on the fly by `method_missing`.
// There is no `method_missing` and no `super`: accessors are compiled.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.method_missing("title");
}

fn main() {}
// probe-expects: E0599
