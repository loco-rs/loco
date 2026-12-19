// aggregations_test.rb:151 `customers(:barney).fullname_no_converter = { first: "Barney", last: "Stinson" }`
// stores the hash's `to_s` in the name column, because there is no converter. An aggregate without a
// `Convert` impl takes only its own type, so assigning a hash (a tuple of parts) does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::{Customer, Money};

fn main() {}

fn assign(customer: Customer) {
    let _ = customer.change().compose_from::<Money, _>(("Barney", "Stinson"));
}
