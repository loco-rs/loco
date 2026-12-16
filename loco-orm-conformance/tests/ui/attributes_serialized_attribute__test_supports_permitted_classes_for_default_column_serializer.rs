// serialized_attribute_test.rb:712 `Topic.serialize(:content, yaml: { permitted_classes: [Time] })` reconfigures a column's serializer at run time.
// A column's coder is its field type (`Coded<..>`), fixed at compile time; there is no run-time `serialize`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::serialize("content");
}

fn main() {}
// probe-expects: E0599
