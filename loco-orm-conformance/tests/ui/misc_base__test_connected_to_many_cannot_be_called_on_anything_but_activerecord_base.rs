// base_test.rb:2003 `connected_to_many` on a model raises.
// A model does not switch roles: the `Registry` does.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::connected_to_many();
}

fn main() {}
// probe-expects: E0599
