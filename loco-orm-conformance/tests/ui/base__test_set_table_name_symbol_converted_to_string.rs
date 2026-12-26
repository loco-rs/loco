// base_test.rb:1340 `k.table_name = :cold_jokes` assigns a table name at run time: a model's table is the constant of its declaration (`#[model(table_name = ..)]`), there is nothing to assign.

use loco_orm::prelude::*;

#[model(table_name = "funny_jokes")]
pub struct Joke {
    pub id: Id<Joke>,
    pub name: Option<String>,
}

fn f() {
    Joke::set_table_name("cold_jokes");
}

fn main() {}
// probe-expects: E0599
