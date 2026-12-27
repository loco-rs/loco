// base_test.rb:1955 `connected_to(role:, shard:)` on a non-abstract class raises.
// A model does not switch roles: the `Registry` does.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::connected_to_role_shard();
}

fn main() {}
// probe-expects: E0599
