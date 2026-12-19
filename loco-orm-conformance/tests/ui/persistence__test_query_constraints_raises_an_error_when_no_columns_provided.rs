// persistence_test.rb:1790 `query_constraints` with no columns raises `ArgumentError`. A model's
// constraint columns are `#[model(primary_key = (a, b))]`, which must name 2 to 4 fields; an empty list is
// a macro error.

use loco_orm::prelude::*;

#[model(table_name = "topics", primary_key = ())]
pub struct Topic {
    pub id: i64,
    pub title: Option<String>,
}

fn main() {}
