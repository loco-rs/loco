// attribute_methods_test.rb:1025 `Topic.skip_time_zone_conversion_for_attributes = [:field_a]`: a class-level setting written at run time.
// There is no class-level mutable setting: the time zone is a value passed to the operation.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::set_skip_time_zone_conversion_for_attributes(&["field_a"]);
}

fn main() {}
// probe-expects: E0599
