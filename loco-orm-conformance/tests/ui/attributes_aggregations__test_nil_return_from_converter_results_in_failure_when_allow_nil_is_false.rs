// aggregations_test.rb:124 `customers(:barney).gps_location = ""` raises NoMethodError: `gps_location` has no
// converter, so the String is asked for the parts of a GpsLocation. A value of another type is
// assigned through a `Convert` impl for it; `GpsLocation` has none.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::{Customer, GpsLocation};

fn main() {}

fn assign(customer: Customer) {
    let _ = customer.change().compose_from::<GpsLocation, _>("");
}
