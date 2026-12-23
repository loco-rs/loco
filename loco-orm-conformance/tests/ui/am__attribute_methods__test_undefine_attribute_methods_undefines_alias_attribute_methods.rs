// attribute_methods_test.rb:258 `undefine_attribute_methods` removes the alias methods.
// An attribute and its aliases are part of the compiled struct; they are not defined or undefined at run time.

use loco_orm::prelude::*;

#[model(primary_key = none, alias_attribute(subject_to_be_undefined = "title"))]
pub struct Topic {
    pub title: Option<String>,
}

fn probe() {
    Topic::undefine_attribute_methods();
}

fn main() {}
// probe-expects: E0599
