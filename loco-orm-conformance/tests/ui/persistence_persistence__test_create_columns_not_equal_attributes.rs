// persistence_test.rb:732 `Topic.instantiate("title" => .., "does_not_exist" => "test")` then save: the instantiated record carries an attribute the table has no column for.
// A model is a struct of its columns: there is no way to hand it an attribute it does not have, so the setter does not exist.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn build() {
    let _ = Topic::new().set(Topic::title, "Another New Topic").set(Topic::does_not_exist, "test");
}

fn main() {}
// probe-expects: E0599
