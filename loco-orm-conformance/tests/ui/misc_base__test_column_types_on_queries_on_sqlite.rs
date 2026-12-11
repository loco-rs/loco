// base_test.rb:1692 `exec_query(..).column_types["id"]` is the adapter's integer type object.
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
