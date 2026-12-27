// yaml_serialization_test.rb:136 `author.name = "Sean"; dumped.name_was`: a record carries its pending changes.
// A record is a plain value: pending changes live in a changeset (`record.change()`), so the record has no `parent_id_was`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub parent_id: Option<i32>,
}

fn probe(topic: Topic) {
    let _ = topic.parent_id_was();
}

fn main() {}
// probe-expects: E0599
