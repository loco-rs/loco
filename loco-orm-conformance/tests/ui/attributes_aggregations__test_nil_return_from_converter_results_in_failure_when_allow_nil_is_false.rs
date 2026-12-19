// aggregations_test.rb:124 `customers(:barney).gps_location = ""` raises NoMethodError when the
// converter returns nil for an aggregate without `allow_nil`. `Money` has no `ConvertNil`
// impl, so a nil-returning conversion into it does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::{Customer, Money};

fn main() {}

fn assign(customer: Customer) {
    let _ = customer.change().compose_from_nil::<Money, _>("");
}
