// attribute_methods_test.rb:1072 `Topic.new(hello: "world")` raises `UnknownAttributeError`
// (`error.record`, `error.attribute`, the message). A create shape has one typed setter per
// column, so an attribute the model does not have is not a method.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn build() {
    let _ = Topic::new().set(Topic::hello, "world");
}

fn main() {}
// probe-expects: E0599
