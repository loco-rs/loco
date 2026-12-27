//! Casts that follow ActiveModel's types: zones and offsets, ranges, scales, and what counts as a change.
#![allow(clippy::unwrap_used)]

use std::str::FromStr;

use loco_orm::cast::{self, BigIntegerAttr, BinaryAttr, DecimalAttr, TimeAttr};
use loco_orm::types::{AttributeInput, AttributeType, IntegerAttr};
use loco_orm::{Decimal, Error};

fn decimal(text: &str) -> Decimal {
    Decimal::from_str(text).unwrap()
}

#[test]
fn a_date_time_applies_its_zone() {
    let read = |text: &str| cast::datetime(text).map(|t| t.to_rfc3339());
    assert_eq!(
        read("Wed, 04 Sep 2013 03:00:00 EAT").unwrap(),
        "2013-09-04T00:00:00+00:00"
    );
    assert_eq!(
        read("2020-01-01 10:00:00+02:00").unwrap(),
        "2020-01-01T08:00:00+00:00"
    );
    assert_eq!(read("not a time"), None);
}

#[test]
fn a_time_of_day_applies_its_offset() {
    let read = |text: &str| cast::time(text).map(|t| t.to_string());
    assert_eq!(read("06:07:08").unwrap(), "06:07:08");
    assert_eq!(read("2015-06-13T19:45:54+03:00").unwrap(), "16:45:54");
    // The offset can stand apart, and can have a colon.
    for offset in ["+04:30", "+0430"] {
        let text = format!("2000-07-01 00:00:00 {offset}");
        assert_eq!(read(&text).unwrap(), "19:30:00", "{text}");
    }
    let value = TimeAttr::<6>::cast("16:45:54".into()).unwrap().unwrap();
    assert_eq!(value.to_string(), "16:45:54");
}

#[test]
fn a_decimal_rounds_to_its_scale() {
    type Price = DecimalAttr<8, 2>;
    assert_eq!(Price::cast("1.239".into()).unwrap(), Some(decimal("1.24")));
    assert_eq!(
        cast::decimal_value(AttributeInput::Ratio(1, 3), Some(4), None),
        Some(decimal("0.3333"))
    );
    assert_eq!(Price::cast("".into()).unwrap(), None);
}

#[test]
fn a_number_past_the_range_is_refused_on_the_way_out() {
    assert_eq!(
        cast::integer_in_range(i128::from(i32::MAX), 4).unwrap(),
        2_147_483_647
    );
    let refused = cast::integer_in_range(i128::from(i32::MAX) + 1, 4).unwrap_err();
    assert!(matches!(
        refused.into_error(),
        Error::ValueOutOfRange { .. }
    ));
    let big = 9_999_999_999_999_999_999_999_999_999_999_i128;
    assert_eq!(BigIntegerAttr::cast(big.into()).unwrap(), Some(big));
    // Rails reads the first 16 bytes of a text, `limit * 4`.
    let text = big.to_string();
    assert_eq!(
        BigIntegerAttr::cast(text.as_str().into()).unwrap(),
        text[..16].parse().ok()
    );
    assert_eq!(BigIntegerAttr::serialize(&-big), -big);
    assert!(cast::integer_in_range(big, 8).is_err());
}

#[test]
fn nan_and_infinity_cast_to_nothing() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(IntegerAttr::<i32>::cast(value.into()).unwrap(), None);
    }
}

#[test]
fn binary_keeps_the_bytes_of_a_text() {
    assert_eq!(BinaryAttr::cast("1".into()).unwrap(), Some(b"1".to_vec()));
}

#[test]
fn a_text_that_is_no_number_is_a_change_from_zero() {
    let changed = |old: i64, text: &str| {
        let input = AttributeInput::from(text);
        let new = IntegerAttr::<i32>::cast(input.clone()).unwrap();
        IntegerAttr::<i32>::changed_by(Some(&old), new.as_ref(), &input)
    };
    assert!(changed(0, "wibble"));
    assert!(!changed(0, "0"));
    assert!(!changed(5, "5wibble"));
    assert!(changed(5, "6"));
}
