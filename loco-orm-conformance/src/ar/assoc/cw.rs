//! Unit CW (D459): models of the create-with / built-record rows.
#![allow(missing_docs)]

use loco_orm::prelude::*;

fn defaulty(q: Query<CwBulb>) -> Query<CwBulb> {
    q.filter(CwBulb::name.eq("defaulty"))
}

/// `Car`: `has_many :foo_bulbs, -> { where(name: "foo") }, class_name: "Bulb"`.
#[model(table = "cars")]
#[has_many(foo_bulbs: CwBulb, foreign_key = car_id, scope = |q| q.unscope(CwBulb::name).filter(CwBulb::name.eq("foo")))]
pub struct CwCar {
    pub id: Id<CwCar>,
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
crate::ser_model!(CwCar);

/// `Bulb`: `default_scope { where(name: "defaulty") }`, `belongs_to :car`.
#[model(table = "bulbs", default_scope = defaulty)]
#[belongs_to(car: CwCar)]
pub struct CwBulb {
    #[column(name = "ID")]
    pub id: Id<CwBulb>,
    pub car_id: Option<Id<CwCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(CwBulb);
