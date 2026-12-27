// base_test.rb:347 `topic.send(:approved=, true)` calls a protected mutator by name.
// A method is not called by a string name, and a field's visibility is the compiler's.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.send_protected_mutator("approved", true);
}

fn main() {}
// probe-expects: E0599
