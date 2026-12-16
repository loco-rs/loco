// persistence_test.rb:779 `Topic.instantiate(topic.attributes.merge("does_not_exist" => "test"))` then save.
// A model is a struct of its columns: there is no way to hand it an attribute it does not have, so the setter does not exist.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn build() {
    let _ = Topic::new().title("Another New Topic").does_not_exist("test");
}

fn main() {}
// probe-expects: E0599
