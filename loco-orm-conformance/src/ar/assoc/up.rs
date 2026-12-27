//! Unit UP (D212): the `Car` / `Bulb` pair of `has_one_associations_test.rb`
//! (`test_association_keys_bypass_attribute_protection`): `has_one :bulb`.

use loco_orm::prelude::*;

/// `Car`: `has_one :bulb`.
#[model(table_name = "cars")]
#[has_one(bulb: UpBulb, foreign_key = car_id)]
pub struct UpCar {
    pub id: Id<UpCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(UpCar);

/// `Bulb`: `belongs_to :car`. The table's key column is `ID`.
#[model(table_name = "bulbs")]
#[belongs_to(car: UpCar, foreign_key = car_id)]
pub struct UpBulb {
    #[column(name = "ID")]
    pub id: Id<UpBulb>,
    pub car_id: Option<Id<UpCar>>,
    pub name: Option<String>,
}
crate::ser_model!(UpBulb);
