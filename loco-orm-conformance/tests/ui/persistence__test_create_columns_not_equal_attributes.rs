// persistence_test.rb:732 `Topic.instantiate("title" => .., "does_not_exist" => "test")`: a row
// holding an attribute that is no column, saved without error. A model's fields are its columns:
// there is no setter for a name that is not one, so the extra attribute does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn main() {
    let _ = Topic::new().set(Topic::title, "Another New Topic").set(Topic::does_not_exist, "test");
}
// probe-expects: E0599
