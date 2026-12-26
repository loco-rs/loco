// yaml_serialization_test.rb:52 `Topic.new(parent_id: "123").parent_id_before_type_cast`: the value the caller passed, before the column cast it.
// A record holds the cast value in a typed field; the pre-cast input is not kept, so there is nothing to read.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub parent_id: Option<i32>,
}

fn probe(topic: Topic) {
    let _ = topic.parent_id_before_type_cast();
}

fn main() {}
// probe-expects: E0599
