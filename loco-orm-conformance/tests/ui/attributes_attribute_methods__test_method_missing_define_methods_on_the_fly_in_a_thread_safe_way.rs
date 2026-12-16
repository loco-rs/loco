// attribute_methods_test.rb:1206 attribute methods defined on the fly by `method_missing` from several threads.
// Attribute accessors are compiled; there is no `method_missing` and nothing is defined on the fly.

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
