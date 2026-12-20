//! D1253: `filter_attributes` through a typed parent-trait default (Rails `inherited_test.rb:33/37`, where
//! `self.inherited` seeds each subclass's list). `filter_attributes = [..Parent::defaults("car")]` splices
//! an iterable of `AttrFilter`s, and `Model::filter_attributes()` lists the names.

#![allow(clippy::unwrap_used)]

use loco_orm::filter::AttrFilter;
use loco_orm::prelude::*;

/// The parent: every kind filters `secret_attribute` and its own `<kind>_key`.
trait Inherited {
    fn defaults(kind: &str) -> Vec<AttrFilter> {
        vec![
            AttrFilter::name_contains("secret_attribute"),
            AttrFilter::name_contains(&format!("{kind}_key")),
        ]
    }
}

struct Base;
impl Inherited for Base {}

#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "at_logins", filter_attributes = [..Base::defaults("car")])]
pub struct Car {
    pub id: Id<Car>,
    pub name: Option<String>,
    pub secret_attribute: Option<String>,
    pub car_key: Option<String>,
}

#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "at_logins", filter_attributes = [..Base::defaults("computer")])]
pub struct Computer {
    pub id: Id<Computer>,
    pub name: Option<String>,
    pub secret_attribute: Option<String>,
    pub computer_key: Option<String>,
}

/// Parent defaults plus an entry of its own.
#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "at_logins", filter_attributes = [..Base::defaults("bike"), AttrFilter::name_contains("serial")])]
pub struct Bike {
    pub id: Id<Bike>,
    pub secret_attribute: Option<String>,
    pub bike_key: Option<String>,
    pub serial: Option<String>,
}

#[test]
fn subclasses_get_their_parents_defaults() {
    assert_eq!(Car::filter_attributes(), ["secret_attribute", "car_key"]);
    assert_eq!(
        Computer::filter_attributes(),
        ["secret_attribute", "computer_key"]
    );
    assert_eq!(
        Bike::filter_attributes(),
        ["secret_attribute", "bike_key", "serial"]
    );
}

#[test]
fn inherited_filters_redact_debug() {
    let car = Car {
        id: Id::new(1),
        name: Some("a".into()),
        secret_attribute: Some("s".into()),
        car_key: Some("k".into()),
    };
    let shown = format!("{car:?}");
    assert!(shown.contains("[FILTERED]") && !shown.contains("\"s\"") && !shown.contains("\"k\""));
    assert!(shown.contains("\"a\""));
}
