// base_test.rb:1317 `k.table_name = "cold_jokes"` changes the table of an existing class: the table is a constant of the model, not assignable.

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
