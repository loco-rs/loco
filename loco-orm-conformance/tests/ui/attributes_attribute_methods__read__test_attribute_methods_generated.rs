// attribute_methods/read_test.rb:59 `method_defined?(:one)` before and after `define_attribute_methods`.
// Accessors are compiled into the struct by `#[model]`; there is nothing to define at run time.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::define_attribute_methods();
}

fn main() {}
// probe-expects: E0599
