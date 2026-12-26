// base_test.rb:2003 `connected_to_many` on a class other than `ActiveRecord::Base` raises.
// `Scope::on(&[..])` is the one entry for a swap of several classes: a model has no method for it.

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
