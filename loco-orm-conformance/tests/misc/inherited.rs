//! `inherited_test.rb` (D3202): `Inherited::Car` / `Inherited::Computer` get their `filter_attributes`
//! from a parent's `inherited` hook. Typed models have no subclass hook: each states its list
//! from the shared parent default (`filter_attributes = [..Base::defaults("car")]`).
use loco_orm::filter::AttrFilter;
use loco_orm::prelude::*;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check;
use loco_orm_conformance::prelude::*;

/// `Device.inherited` / `Vehicle.inherited`: `[:secret_attribute, :"<kind>_key"]`.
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

#[model(table_name = "cars", filter_attributes = [..Base::defaults("car")])]
#[allow(
    clippy::struct_field_names,
    reason = "the field name is the Rails column name"
)]
pub struct Car {
    pub id: Id<Car>,
    pub secret_attribute: Option<String>,
    pub car_key: Option<String>,
}

#[model(table_name = "computers", filter_attributes = [..Base::defaults("computer")])]
#[allow(
    clippy::struct_field_names,
    reason = "the field name is the Rails column name"
)]
pub struct Computer {
    pub id: Id<Computer>,
    pub secret_attribute: Option<String>,
    pub computer_key: Option<String>,
}

fn symbols(names: &[String]) -> Vec<Sym> {
    names.iter().map(|n| Sym::new(n)).collect()
}

#[tokio::test]
async fn inherited__test_super_before_filter_attributes() {
    let cx = Cx::new(&[]).await;
    let _ = cx.db();
    check("L34", &symbols(&Car::filter_attributes()));
}

#[tokio::test]
async fn inherited__test_super_after_filter_attributes() {
    let cx = Cx::new(&[]).await;
    let _ = cx.db();
    check("L38", &symbols(&Computer::filter_attributes()));
}
