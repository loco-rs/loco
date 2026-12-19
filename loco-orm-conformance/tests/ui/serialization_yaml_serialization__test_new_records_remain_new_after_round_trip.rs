// yaml_serialization_test.rb:65 `yaml_load(YAML.dump(topic)).new_record?`: a record is either new or persisted.
// A model value is always a stored row; an unsaved record is the `NewTopic` draft, which has no `new_record?`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub parent_id: Option<i32>,
}

fn probe(topic: Topic) {
    let _ = topic.new_record();
}

fn main() {}
// probe-expects: E0599
