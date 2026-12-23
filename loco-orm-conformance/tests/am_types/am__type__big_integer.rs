//! `type/big_integer_test.rb`.
//!
//! The oracle compares a number past 64 bits as a float, so loco-orm's own
//! `xa_cast_rails` test compares every digit.

use loco_orm::cast::BigIntegerAttr;
use loco_orm::types::{AttributeInput, AttributeType};
use loco_orm_conformance::prelude::*;

const LARGE: i128 = 9_999_999_999_999_999_999_999_999_999_999;

fn cast(input: impl Into<AttributeInput>) -> i128 {
    BigIntegerAttr::cast(input.into()).unwrap().unwrap()
}

/// A number class of the application's own: it says what it casts from.
struct CustomNumber(i128);

impl From<CustomNumber> for AttributeInput {
    fn from(number: CustomNumber) -> Self {
        number.0.into()
    }
}

#[tokio::test]
async fn am__type__big_integer__test_type_cast_big_integer() {
    let _cx = Cx::active_model().await;
    check("L20", &cast(1));
    check("L21", &cast("1"));
}

#[tokio::test]
async fn am__type__big_integer__test_small_values() {
    let _cx = Cx::active_model().await;
    check("L26", &BigIntegerAttr::serialize(&-LARGE));
}

#[tokio::test]
async fn am__type__big_integer__test_large_values() {
    let _cx = Cx::active_model().await;
    check("L31", &BigIntegerAttr::serialize(&LARGE));
}

#[tokio::test]
async fn am__type__big_integer__test_integer_like_classes_that_are_greater_than_4_bytes_still_serialize(
) {
    let _cx = Cx::active_model().await;
    let value = cast(CustomNumber(LARGE));
    check("L38", &BigIntegerAttr::serialize(&value));
}

#[tokio::test]
async fn am__type__big_integer__test_serialize_cast_value_is_equivalent_to_serialize_after_cast() {
    let _cx = Cx::active_model().await;
    let value = cast(LARGE);
    check("L45", &BigIntegerAttr::try_serialize(&value).unwrap());
    check("L46", &BigIntegerAttr::try_serialize(&-value).unwrap());
}
