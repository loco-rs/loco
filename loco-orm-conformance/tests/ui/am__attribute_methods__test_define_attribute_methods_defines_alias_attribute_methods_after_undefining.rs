// attribute_methods_test.rb:122 `define_attribute_methods` brings back the aliases `undefine_attribute_methods` removed.
// An attribute and its aliases are part of the compiled struct; they are not defined or undefined at run time.

use loco_orm::prelude::*;

#[model(primary_key = none, alias_attribute(aliased_title_to_be_redefined = "title"))]
pub struct Topic {
    pub title: Option<String>,
}

fn probe() {
    Topic::define_attribute_methods();
}

fn main() {}
// probe-expects: E0599
