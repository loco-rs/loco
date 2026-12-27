// attribute_methods_test.rb:1532 `alias_attribute :saved_title, :title_in_database` raises
// `ArgumentError` ("`title_in_database` is not an attribute"). An alias is a second const of a
// column's type, so naming something that is not a column is an unresolved type.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

impl Topic {
    pub const saved_title: topic::title_in_database = topic::title_in_database;
}

fn main() {}
// probe-expects: E0425
