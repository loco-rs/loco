// attribute_methods_test.rb:1102 a global method is overwritten by a subclass's attribute method.
// A model is a struct: there are no subclasses and no global methods to overwrite.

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
