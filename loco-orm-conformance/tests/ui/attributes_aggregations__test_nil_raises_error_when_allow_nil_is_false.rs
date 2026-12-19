// aggregations_test.rb:96 `customers(:david).balance = nil` raises NoMethodError: `balance` is
// `composed_of` without `allow_nil`, so nil has no decomposition. A value that cannot be nil
// has no `ComposedNil` impl, and assigning nil to it does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::{Customer, Money};

fn main() {}

fn assign(customer: Customer) {
    let _ = customer.change().compose_none::<Money>();
}
