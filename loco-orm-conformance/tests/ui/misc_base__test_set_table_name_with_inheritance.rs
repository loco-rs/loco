// base_test.rb:1358 `def k.table_name; super + "ks"; end` overrides the inherited table name. A `#[model]` fixes `TABLE`; writing a
// second `impl Model` for the same type to change it is a conflicting implementation (D3116).
use loco_orm::prelude::*;

#[model(table = "foo")]
pub struct Foo {
    pub id: Id<Foo>,
}

impl loco_orm::Model for Foo {
    const TABLE: &'static str = "foosks";
}

fn main() {}
