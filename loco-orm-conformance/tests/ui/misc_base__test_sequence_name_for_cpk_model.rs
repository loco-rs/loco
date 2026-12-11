// base_test.rb:1375 `Cpk::Book.sequence_name` is nil for a composite key.
// A model has no `sequence_name` accessor: `Db::reset_key_sequence` is the only sequence operation.

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::sequence_name();
}

fn main() {}
// probe-expects: E0599
