// base_test.rb:1804 `FirstAbstractClass.columns_hash` raises `TableNotSpecified`.
// A model always has a table (`#[model(table_name = ..)]`): a model without one does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::columns_hash_abstract();
}

fn main() {}
// probe-expects: E0599
