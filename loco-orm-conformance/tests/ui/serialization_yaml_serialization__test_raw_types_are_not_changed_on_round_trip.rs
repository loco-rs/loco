// yaml_serialization_test.rb:53 `Topic.new(parent_id: "123")` keeps "123" beside the number it is cast to, through a YAML round
// trip. An integer column takes an integer, so the text never gets into the record.
use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub parent_id: Option<i32>,
}

fn main() {
    let _ = Topic::new().set(Topic::parent_id, "123");
}
