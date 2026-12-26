// attribute_methods_test.rb:1198 `klass.define_attribute_method(:foo)` / `("bar")`.
// Attribute methods are not defined by name at run time; a column is a typed field.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::define_attribute_method("foo");
}

fn main() {}
// probe-expects: E0599
