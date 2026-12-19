// associations_test.rb:103 `has_many(:wheels, name: "wheels")` raises `ArgumentError` (bad collection keys). The `has_many` macro lists the options it knows and rejects any other.

use loco_orm::prelude::*;

#[model(table_name = "cars")]
#[has_many(wheels: Wheel, name = "wheels")]
pub struct Car {
    pub id: Id<Car>,
}

#[model(table_name = "wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    pub car_id: Option<Id<Car>>,
}

fn main() {}
