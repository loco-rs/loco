// persistence_test.rb:1663 `add_column(:topics, :foo)`, `Topic.reset_column_information`, then
// `child_class.new(foo: :bar).foo` on a subclass: the new column is an attribute at run time. A
// model's columns are the fields of its struct, fixed when it compiles: a column added later is not
// one.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn main() {
    let _ = Topic::new().set(Topic::foo, "bar");
}
// probe-expects: E0599
