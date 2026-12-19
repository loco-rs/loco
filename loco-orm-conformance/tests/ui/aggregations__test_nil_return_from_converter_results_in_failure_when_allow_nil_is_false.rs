// aggregations_test.rb:124 `customers(:barney).gps_location = ""` raises NoMethodError: the converter returns nil
// for a blank string and the aggregate is `allow_nil: false`. A converter of such an aggregate is `Convert`,
// which returns the value object itself; one that returns `Option<Self>` is not that impl.

use loco_orm::prelude::*;
use loco_orm::{AggregateInfo, Composed, ComposedWrite, Convert, Part};

#[model(table_name = "customers")]
pub struct Customer {
    pub id: Id<Customer>,
    pub gps_location: Option<String>,
}

pub struct GpsLocation {
    pub gps_location: String,
}

impl Composed<Customer> for GpsLocation {
    fn matches(&self) -> Cond<Customer> {
        Customer::gps_location.eq(self.gps_location.clone())
    }
    fn blank() -> Cond<Customer> {
        Customer::gps_location.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        row.gps_location.clone().map(|gps_location| Self { gps_location })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("gps_location").map(Customer::gps_location, "gps_location")
    }
}

impl ComposedWrite<Customer> for GpsLocation {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::gps_location, self.gps_location.clone())]
    }
}

impl Convert<Customer, &str> for GpsLocation {
    fn convert(input: &str) -> Option<Self> {
        (!input.is_empty()).then(|| Self {
            gps_location: input.to_owned(),
        })
    }
}

fn main() {}
