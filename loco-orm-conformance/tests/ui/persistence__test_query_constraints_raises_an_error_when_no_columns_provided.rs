// persistence_test.rb:1790 `query_constraints` with no columns raises `ArgumentError`. The macro refuses an empty list.
use loco_orm::prelude::*;

#[model(table_name = "topics", query_constraints = ())]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn main() {}
