// attribute_methods_test.rb:1317 `super` with no parent method raises `NoMethodError`.
// A call to a method a model does not have is a compile error (E0599), not a run-time `NoMethodError`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.method_missing("nonexistent");
}

fn main() {}
// probe-expects: E0599
