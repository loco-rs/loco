// base_test.rb:239 `topic.dup.previous_changes` equals the original's.
// A copy of a record is a new draft; it has no `previous_changes` (those belong to a `Saved` an update returned).

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    let _ = Topic::new().previous_changes();
}

fn main() {}
// probe-expects: E0599
