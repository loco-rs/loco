//! Unit MI / D262: models for rows that need a declaration no shared model has.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Car` with the optimistic lock and `has_many :wheels, as: :wheelable`.
#[model(table = "cars")]
#[has_many(wheels: MiWheel, as = wheelable, dependent = delete)]
pub struct MiCar {
    pub id: Id<MiCar>,
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(MiCar);

/// `Wheel`: `belongs_to :wheelable, polymorphic: true, counter_cache: true,
/// touch: :wheels_owned_at`.
#[model(table = "wheels")]
pub struct MiWheel {
    pub id: Id<MiWheel>,
    pub size: Option<i32>,
    #[morph_to(MiCar, counter_cache = wheels_count, touch = wheels_owned_at)]
    pub wheelable: MiWheelWheelable,
}
crate::ser_model!(MiWheel);
