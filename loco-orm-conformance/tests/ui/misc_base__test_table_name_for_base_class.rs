// base_test.rb:522 `ActiveRecord::Base.table_name` is nil.
// `Base` is a registry of pools, not a model: it has no table name.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    loco_orm::Base::table_name();
}

fn main() {}
// probe-expects: E0599
