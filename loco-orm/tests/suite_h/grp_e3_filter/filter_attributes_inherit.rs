//! `inherited_test.rb` `test_super_before_filter_attributes` / `test_super_after_filter_attributes`:
//! two models sharing a base shape each carry their own `filter_attributes` list
//! (`[secret_attribute, <model>_key]`), and neither inherits or leaks the other's.
#![allow(dead_code)]

use loco_orm::filter::AttrFilter;
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

use super::common;

#[model(
    table_name = "fi_devices",
    filter_attributes = [AttrFilter::column(Car::secret_attribute), AttrFilter::column(Car::car_key)]
)]
#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
pub struct Car {
    pub id: Id<Car>,
    pub secret_attribute: Option<String>,
    pub car_key: Option<String>,
    pub computer_key: Option<String>,
}

#[model(
    table_name = "fi_devices",
    filter_attributes = [AttrFilter::column(Computer::secret_attribute), AttrFilter::column(Computer::computer_key)]
)]
#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
pub struct Computer {
    pub id: Id<Computer>,
    pub secret_attribute: Option<String>,
    pub car_key: Option<String>,
    pub computer_key: Option<String>,
}

const fn ddl(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Postgres => {
            "CREATE TABLE fi_devices (id bigserial PRIMARY KEY, secret_attribute text, car_key text, computer_key text)"
        }
        _ => {
            "CREATE TABLE fi_devices (id INTEGER PRIMARY KEY AUTOINCREMENT, secret_attribute TEXT, car_key TEXT, computer_key TEXT)"
        }
    }
}

#[tokio::test]
async fn each_model_filters_its_own_list() {
    for db in common::dbs("fi_inherit").await {
        raw::execute(ddl(db.dialect())).run().on(&db).await.unwrap();
        let car = Car::new()
            .set(Car::secret_attribute, "s")
            .set(Car::car_key, "ck")
            .set(Car::computer_key, "pk")
            .create()
            .on(&db)
            .await
            .unwrap();
        let computer = Computer::query().first().on(&db).await.unwrap().unwrap();

        // `Inherited::Car.filter_attributes == [:secret_attribute, :car_key]`
        let shown = format!("{car:?}");
        assert!(
            shown.contains("secret_attribute: \"[FILTERED]\"")
                || shown.contains("secret_attribute: [FILTERED]"),
            "{shown}"
        );
        assert!(
            shown.contains("car_key: [FILTERED]") || shown.contains("car_key: \"[FILTERED]\""),
            "{shown}"
        );
        assert!(shown.contains("computer_key: Some(\"pk\")"), "{shown}");

        // `Inherited::Computer.filter_attributes == [:secret_attribute, :computer_key]`
        let shown = format!("{computer:?}");
        assert!(shown.contains("[FILTERED]"), "{shown}");
        assert!(
            !shown.contains("\"s\"") && !shown.contains("\"pk\""),
            "{shown}"
        );
        assert!(shown.contains("car_key: Some(\"ck\")"), "{shown}");
    }
}
