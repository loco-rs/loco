// base_test.rb:1685 `exec_query("SELECT 1 AS test").column_types["test"]` is an Integer type object.
// A raw result has typed columns by the Rust type it is read as; there is no result with run-time type objects.

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::column_types();
}

fn main() {}
// probe-expects: E0599
