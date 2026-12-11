// base_test.rb:930 `attribute_names.index_with { |name| category.public_send(name) }`: an attribute read by its name as a string.
// Attributes are read through typed columns or fields; a method is not called by a string name (SPEC: no dynamic dispatch).

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    let _ = topic.public_send("title");
}

fn main() {}
// probe-expects: E0599
