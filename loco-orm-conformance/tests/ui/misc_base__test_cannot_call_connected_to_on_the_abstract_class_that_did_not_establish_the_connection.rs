// base_test.rb:1969 `connected_to` on an abstract class that did not establish the connection raises.
// A model does not switch roles: the `Registry` does.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::connected_to();
}

fn main() {}
// probe-expects: E0599
