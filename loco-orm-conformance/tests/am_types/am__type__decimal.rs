//! `type/decimal_test.rb`.

use loco_orm::cast::{self, DecimalAttr};
use loco_orm::types::{AttributeInput, AttributeType};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// `Decimal.new`, with neither precision nor scale.
fn cast(input: impl Into<AttributeInput>) -> Option<Decimal> {
    cast::decimal_value(input.into(), None, None)
}

/// `Decimal.new(precision:, scale:)`.
fn cast_to(precision: u32, scale: Option<u32>, input: impl Into<AttributeInput>) -> Decimal {
    cast::decimal_value(input.into(), Some(precision), scale).unwrap()
}

/// `Rational(n, 3)`.
const fn thirds(n: i64) -> AttributeInput {
    AttributeInput::Ratio(n, 3)
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal() {
    let _cx = Cx::active_model().await;
    check("L10", &cast(Decimal::ZERO));
    check("L11", &cast(123.0));
    check("L12", &cast("1"));
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal_from_invalid_string() {
    let _cx = Cx::active_model().await;
    check("L17", &cast(""));
    check("L18", &cast("1ignore"));
    check("L19", &cast("bad1"));
    check("L20", &cast("bad"));
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal_from_float_with_large_precision() {
    let _cx = Cx::active_model().await;
    check("L25", &cast_to(f64::DIGITS + 2, None, 123.0));
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_from_float_with_unspecified_precision() {
    let _cx = Cx::active_model().await;
    check("L30", &cast(22.68));
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal_from_rational_with_precision() {
    let _cx = Cx::active_model().await;
    check("L35", &cast_to(2, None, thirds(1)));
    check("L36", &cast_to(2, None, thirds(2)));
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal_from_rational_with_precision_and_scale() {
    let _cx = Cx::active_model().await;
    check("L41", &cast_to(4, Some(2), thirds(1)));
    check("L42", &cast_to(4, Some(2), thirds(2)));
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal_from_rational_without_precision_defaults_to_18_36(
) {
    let _cx = Cx::active_model().await;
    check("L47", &cast(thirds(1)));
    check("L48", &cast(thirds(2)));
}

/// An application's own type that says which decimal it is.
struct RespondsToD;

impl From<RespondsToD> for AttributeInput {
    fn from(_: RespondsToD) -> Self {
        Decimal::ONE.into()
    }
}

#[tokio::test]
async fn am__type__decimal__test_type_cast_decimal_from_object_responding_to_d() {
    let _cx = Cx::active_model().await;
    check("L57", &cast(RespondsToD));
}

/// L69 and L70 compare a `BigDecimal` NaN, a value `Decimal` does not have.
#[tokio::test]
async fn am__type__decimal__test_changed() {
    let _cx = Cx::active_model().await;
    let changed = |old: i64, new: i64, assigned: &str| {
        DecimalAttr::<10, 0>::changed_by(
            Some(&Decimal::from(old)),
            Some(&Decimal::from(new)),
            &assigned.into(),
        )
    };
    check("L63", &changed(0, 0, "wibble"));
    check("L64", &changed(5, 0, "wibble"));
    check("L65", &changed(5, 5, "5.0wibble"));
    check("L66", &changed(5, 5, "5.0"));
    check("L67", &changed(-5, -5, "-5.0"));
    check("L68", &changed(5, 5, "0.5e+1"));
    unchecked("L69", &["refute"], "a `Decimal` is never NaN");
    unchecked("L70", &["assert"], "a `Decimal` is never NaN");
}

#[tokio::test]
async fn am__type__decimal__test_scale_is_applied_before_precision_to_prevent_rounding_errors() {
    let _cx = Cx::active_model().await;
    #[allow(clippy::excessive_precision, reason = "the number Rails' test gives")]
    let float = 1.250_473_853_637_869_f64;
    check("L76", &DecimalAttr::<5, 3>::cast(float.into()).unwrap());
    check(
        "L77",
        &DecimalAttr::<5, 3>::cast("1.250473853637869".into()).unwrap(),
    );
}
