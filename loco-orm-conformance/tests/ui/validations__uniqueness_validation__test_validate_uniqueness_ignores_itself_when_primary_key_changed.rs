// validations/uniqueness_validation_test.rb:604 `t.id += 1` on a saved topic, then `valid?` and
// `save`. A changeset has no setter for the key and `set_some` refuses it, so a record's id
// cannot be moved.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    #[validate(uniqueness)]
    pub title: Option<String>,
}

fn main() {
    let _ = |t: Topic| t.change().set_some(Topic::id, Some(1));
}
