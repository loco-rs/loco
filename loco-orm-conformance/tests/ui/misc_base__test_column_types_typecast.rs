// base_test.rb:1665 `Topic.instantiate(attrs, types)`: a per-call type override for a column.
// A column's type is the field's Rust type, fixed at compile time; `instantiate` takes no run-time type map.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    let _ = Topic::instantiate(std::collections::HashMap::<String, String>::new(), std::collections::HashMap::<String, String>::new());
}

fn main() {}
// probe-expects: E0599
