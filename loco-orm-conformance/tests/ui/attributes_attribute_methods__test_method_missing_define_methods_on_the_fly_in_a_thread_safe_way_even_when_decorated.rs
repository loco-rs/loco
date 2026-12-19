// attribute_methods_test.rb:1228 the same, with a decorated `method_missing`.
// Attribute accessors are compiled; there is no `method_missing` to decorate.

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
