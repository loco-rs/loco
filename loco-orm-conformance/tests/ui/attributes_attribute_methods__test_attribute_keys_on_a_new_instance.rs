// attribute_methods_test.rb:201 `Topic.new.title2` raises `NoMethodError`. An attribute is a typed
// column of the `#[model]` struct, so a name the table does not have is no associated column.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn read() -> Option<String> {
    Topic::new().attribute(Topic::title2)
}

fn main() {}
// probe-expects: E0599
