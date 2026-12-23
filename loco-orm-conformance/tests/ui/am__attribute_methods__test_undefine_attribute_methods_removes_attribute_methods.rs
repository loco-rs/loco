// attribute_methods_test.rb:250 `undefine_attribute_methods` removes the attribute methods.
// An attribute and its aliases are part of the compiled struct; they are not defined or undefined at run time.

use loco_orm::prelude::*;

#[model(primary_key = none, alias_attribute(subject = "title"))]
pub struct Topic {
    pub title: Option<String>,
}

fn probe() {
    Topic::undefine_attribute_methods();
}

fn main() {}
// probe-expects: E0599
