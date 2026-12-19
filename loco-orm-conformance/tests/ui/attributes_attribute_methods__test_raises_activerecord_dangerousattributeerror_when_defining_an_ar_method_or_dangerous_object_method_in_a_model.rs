// attribute_methods_test.rb:752 `klass.instance_method_already_implemented?(:save)` raises `DangerousAttributeError`.
// Attribute names are fields, not methods defined on the class: nothing is generated that could clash with `save`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::instance_method_already_implemented("save");
}

fn main() {}
// probe-expects: E0599
