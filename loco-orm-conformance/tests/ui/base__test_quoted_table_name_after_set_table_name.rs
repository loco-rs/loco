// base_test.rb:1346 `klass.table_name = "foo"` then `"bar"` re-targets a class at run time: the table is a constant of the model, not an assignable setting.

use loco_orm::prelude::*;

#[model(table_name = "funny_jokes")]
pub struct Joke {
    pub id: Id<Joke>,
    pub name: Option<String>,
}

fn f() {
    Joke::set_table_name("foo");
}

fn main() {}
// probe-expects: E0599
