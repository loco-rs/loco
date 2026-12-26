//! `type/float_test.rb`.

use loco_orm::types::{AttributeType, FloatAttr};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

fn cast(text: &str) -> Option<f64> {
    FloatAttr::cast(text.into()).unwrap()
}

#[tokio::test]
async fn am__type__float__test_type_cast_float() {
    let _cx = Cx::active_model().await;
    check("L10", &cast("1"));
}

#[tokio::test]
async fn am__type__float__test_type_cast_float_from_invalid_string() {
    let _cx = Cx::active_model().await;
    check("L15", &cast(""));
    check("L16", &cast("1ignore"));
    check("L17", &cast("bad1"));
    check("L18", &cast("bad"));
}

/// L32 compares a `Float` NaN with a `BigDecimal` one, a value a float attribute cannot hold.
#[tokio::test]
async fn am__type__float__test_changing_float() {
    let _cx = Cx::active_model().await;
    let changed = |old: f64, new: f64, assigned: &str| {
        FloatAttr::changed_by(Some(&old), Some(&new), &assigned.into())
    };
    check("L24", &changed(0.0, 0.0, "wibble"));
    check("L25", &changed(5.0, 0.0, "wibble"));
    check("L26", &changed(5.0, 5.0, "5wibble"));
    check("L27", &changed(5.0, 5.0, "5"));
    check("L28", &changed(5.0, 5.0, "5.0"));
    check("L29", &changed(500.0, 500.0, "0.5E+4"));
    check(
        "L30",
        &FloatAttr::changed_by(None, None, &None::<f64>.into()),
    );
    let nan = f64::NAN;
    check(
        "L31",
        &FloatAttr::changed_by(Some(&nan), Some(&nan), &nan.into()),
    );
    unchecked(
        "L32",
        &["assert"],
        "the new value is a `BigDecimal` NaN; a `Decimal` is never NaN",
    );
}
