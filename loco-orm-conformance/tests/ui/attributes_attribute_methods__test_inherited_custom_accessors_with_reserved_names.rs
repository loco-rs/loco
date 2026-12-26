// attribute_methods_test.rb:1277 a custom accessor with a reserved name inherited by a subclass.
// A model is a struct: there are no subclasses to inherit an accessor.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::subclass();
}

fn main() {}
// probe-expects: E0599
