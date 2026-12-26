// attribute_methods_test.rb:1254 `Topic.new.read_attribute(nil)` answers nil instead of raising. A read names a column
// (`shape.attribute(Topic::title)`), a typed value; `nil` is not a column.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn build() {
    let _ = Topic::new().attribute(None::<()>);
}

fn main() {}
// probe-expects: E0277
