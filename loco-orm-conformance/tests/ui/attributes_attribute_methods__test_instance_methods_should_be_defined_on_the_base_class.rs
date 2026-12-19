// attribute_methods_test.rb:1117 `Topic.define_attribute_methods; Topic.undefine_attribute_methods`.
// Accessors are compiled into the struct; they cannot be undefined at run time, and there are no subclasses.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::undefine_attribute_methods();
}

fn main() {}
// probe-expects: E0599
