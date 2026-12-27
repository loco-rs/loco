// persistence_test.rb:548 `LargeClient.new(..).becomes(Company).extra_size`: the virtual attribute `extra_size` of the subclass is still readable on the parent's instance.
// `becomes` is a conversion into the target struct, and `Company` has no `extra_size` field: reading it is a type error. (The subclass's own value is the struct field `LargeClient::extra_size`.)

use loco_orm::prelude::*;

#[model(table_name = "companies")]
pub struct Company {
    pub id: Id<Company>,
    pub name: Option<String>,
}

fn read(company: Company) -> Option<i64> {
    company.extra_size
}

fn main() {}
// probe-expects: E0609
