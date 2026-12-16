// base_test.rb:1443 `AbstractCompany.table_name` is nil.
// A model is a struct with a table: there are no abstract classes without one.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::abstract_class_table_name();
}

fn main() {}
// probe-expects: E0599
