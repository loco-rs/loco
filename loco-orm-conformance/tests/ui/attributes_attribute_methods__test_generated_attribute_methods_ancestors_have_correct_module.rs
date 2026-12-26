// attribute_methods_test.rb:1378 `Topic.send(:generated_attribute_methods).inspect` is `Topic::GeneratedAttributeMethods`.
// Accessors are not in a generated module; there is no module to inspect.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::generated_attribute_methods();
}

fn main() {}
// probe-expects: E0599
