// attribute_methods_test.rb:1398 an alias attribute overrides a method defined in a parent model.
// A model is a struct: there are no parent models and no methods to override.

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
