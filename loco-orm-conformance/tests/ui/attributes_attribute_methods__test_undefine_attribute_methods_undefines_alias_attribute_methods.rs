// attribute_methods_test.rb:1133 `topic_class.undefine_attribute_methods` removes the alias methods.
// An `alias_attribute` is a compiled constant; it cannot be undefined at run time.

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
