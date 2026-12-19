// attribute_methods_test.rb:189 `klass.primary_key` is cached; `reset_primary_key` is not called again.
// The primary key is the `#[primary_key]` field, fixed at compile time; there is no run-time `reset_primary_key` to avoid calling.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::reset_primary_key();
}

fn main() {}
// probe-expects: E0599
