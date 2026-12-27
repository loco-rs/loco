// primary_keys_test.rb:80 `topic.id = nil` makes `topic.id?` false. A stored record's id is an
// `Id<Topic>`, not an `Option`, so there is no nil to assign.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

fn clear(mut topic: Topic) {
    topic.id = None;
}

fn main() {}
