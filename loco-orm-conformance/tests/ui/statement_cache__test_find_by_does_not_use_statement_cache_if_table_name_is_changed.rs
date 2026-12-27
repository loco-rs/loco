// statement_cache_test.rb:138 `Liquid.table_name = :birds` after a cached `find_by`: a table cannot be changed at run time, so a cached statement can never name a stale table.

use loco_orm::prelude::*;

#[model(table_name = "funny_jokes")]
pub struct Joke {
    pub id: Id<Joke>,
    pub name: Option<String>,
}

fn f() {
    Joke::set_table_name("birds");
}

fn main() {}
// probe-expects: E0599
