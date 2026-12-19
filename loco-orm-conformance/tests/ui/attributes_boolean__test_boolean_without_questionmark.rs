// boolean_test.rb:17 `read_attribute(:has_fun)` on a `Class.new(Boolean)` subclass.
// An attribute is read through its typed column or field; there is no `read_attribute` by name, and no anonymous subclass of a model.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    let _ = topic.read_attribute("title");
}

fn main() {}
// probe-expects: E0599
