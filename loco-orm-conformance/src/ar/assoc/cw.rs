//! Unit CW (D459): models of the create-with / built-record rows.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

fn defaulty(q: Query<CwBulb>) -> Query<CwBulb> {
    q.filter(CwBulb::name.eq("defaulty"))
}

/// `Car`: `has_many :foo_bulbs, -> { where(name: "foo") }, class_name: "Bulb"`.
#[model(table_name = "cars")]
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
#[model(table_name = "bulbs", default_scope = defaulty)]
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

/// `Developer` (`developer.rb`) with `accepts_nested_attributes_for :projects`
/// (`has_and_belongs_to_many :projects`); `ignored_columns = [:first_name, :last_name]`.
#[model(table_name = "developers", params)]
#[has_and_belongs_to_many(projects: CwProject, join_table = "developers_projects",
    foreign_key = "developer_id", association_foreign_key = "project_id", nested)]
pub struct CwDeveloper {
    pub id: Id<CwDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CwDeveloper);

/// `Project` (`project.rb`): the target of the nested `projects`.
#[model(table_name = "projects", params)]
pub struct CwProject {
    pub id: Id<CwProject>,
    pub name: Option<String>,
}
crate::ser_model!(CwProject);
