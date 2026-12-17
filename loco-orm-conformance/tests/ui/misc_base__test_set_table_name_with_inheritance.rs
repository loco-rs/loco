// base_test.rb:1358 `def k.table_name; super + "ks"; end` overrides a class method and calls `super`.
// The table name is the `TABLE` constant of the struct: there is nothing to override or call `super` on.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::table_name_with_super();
}

fn main() {}
// probe-expects: E0599
