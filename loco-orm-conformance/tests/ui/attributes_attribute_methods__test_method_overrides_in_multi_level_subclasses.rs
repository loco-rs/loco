// attribute_methods_test.rb:1079 methods overridden through several levels of subclasses.
// A model is a struct: there are no subclasses and no inherited, overridable methods.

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
