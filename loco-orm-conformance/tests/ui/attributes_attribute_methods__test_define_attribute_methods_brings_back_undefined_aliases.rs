// attribute_methods_test.rb:1154 `topic_class.define_attribute_methods` brings back undefined aliases.
// An `alias_attribute` is a compiled constant; there is nothing to bring back.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::define_attribute_methods();
}

fn main() {}
// probe-expects: E0599
