// attribute_methods_test.rb:960 `record = model.new(bonus_time: [])`: an array assigned to a time attribute is kept as given.
// A time column holds a time: an array or an integer cannot be assigned to it.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe(topic: Topic) {
    topic.assign_bonus_time(vec![1_u8]);
}

fn main() {}
// probe-expects: E0599
