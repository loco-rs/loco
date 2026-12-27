// attribute_methods_test.rb:1524 `alias_attribute :saved_title, :title_in_database` raises `ArgumentError` ("`title_in_database`
// is not an attribute"). An alias names a field of the model, and the macro refuses any other name.
use loco_orm::prelude::*;

#[model(table_name = "topics", alias_attribute(saved_title = "title_in_database"))]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn main() {}
