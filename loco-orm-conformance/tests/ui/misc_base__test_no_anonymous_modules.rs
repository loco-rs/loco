// base_test.rb:119 `Photo.ancestors.select { |m| m.name.nil? }` is empty.
// A model is a struct: it has no ancestor modules to list.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::ancestors();
}

fn main() {}
// probe-expects: E0599
