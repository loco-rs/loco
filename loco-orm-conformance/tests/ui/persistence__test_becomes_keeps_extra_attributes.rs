// persistence_test.rb:548 `LargeClient.new(..).becomes(Company).extra_size`: the subtype's own
// attribute read through the base class, which Ruby serves from the shared attribute set. `Company`
// is a struct without that field: reading it through the base does not compile.

use loco_orm::prelude::*;

#[model(table_name = "companies")]
pub struct Company {
    pub id: Id<Company>,
    pub name: Option<String>,
}

fn main() {
    let company: Company = todo!();
    let _ = company.extra_size;
}
// probe-expects: E0609
