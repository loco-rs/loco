// attribute_methods_test.rb:291 `bool.reload.attributes_before_type_cast["value"]` is the raw `0` the database returned.
// A record holds the typed value; the raw database value is not kept, so there is no `attributes_before_type_cast`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    let _ = topic.attributes_before_type_cast();
}

fn main() {}
// probe-expects: E0599
