//! `type/integer_test.rb`.

use loco_orm::cast;
use loco_orm::types::{AttributeInput, AttributeType, IntegerAttr};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// `Type::Integer.new` has a limit of 4 bytes.
const LIMIT: u32 = 4;

/// The number a value casts to, whether or not the column can hold it.
fn cast(input: impl Into<AttributeInput>) -> Option<i64> {
    IntegerAttr::<i32>::cast(input.into()).unwrap()
}

/// `type.serialize(number)`, which refuses what the limit cannot hold.
fn serialize(number: i128) -> loco_orm::Result<i64> {
    cast::integer_in_range(number, LIMIT).map_err(cast::RangeError::into_error)
}

#[tokio::test]
async fn am__type__integer__test_simple_values() {
    let _cx = Cx::active_model().await;
    check("L11", &cast(""));
    check("L12", &cast(1));
    check("L13", &cast("1"));
    check("L14", &cast("1ignore"));
    check("L15", &cast("bad1"));
    check("L16", &cast("bad"));
    check("L17", &cast(1.7));
    check("L18", &cast(false));
    check("L19", &cast(true));
    check("L20", &cast(None::<i64>));
}

/// A list and a hash reach a cast as JSON. L27 is a range, which no input value is.
#[tokio::test]
async fn am__type__integer__test_random_objects_cast_to_nil() {
    let _cx = Cx::active_model().await;
    check("L25", &cast(serde_json::json!([1, 2])));
    check("L26", &cast(serde_json::json!({ "1": 2 })));
    unchecked(
        "L27",
        &["assert_nil"],
        "a range is no input of an attribute",
    );
}

#[tokio::test]
async fn am__type__integer__test_casting_objects_without_to_i() {
    let _cx = Cx::active_model().await;
    // `Object.new` is no input of an attribute; a date is one, and has no `to_i` in Ruby either.
    let date = loco_orm::types::Date::from_ymd_opt(2004, 4, 15).unwrap();
    check("L32", &cast(date));
}

#[tokio::test]
async fn am__type__integer__test_casting_nan_and_infinity() {
    let _cx = Cx::active_model().await;
    check("L37", &cast(f64::NAN));
    check("L38", &cast(f64::INFINITY));
}

#[tokio::test]
async fn am__type__integer__test_casting_booleans_for_database() {
    let _cx = Cx::active_model().await;
    let serialize = |value: bool| IntegerAttr::<i32>::try_serialize(&cast(value).unwrap()).unwrap();
    check("L43", &serialize(true));
    check("L44", &serialize(false));
}

#[tokio::test]
async fn am__type__integer__test_casting_duration() {
    let _cx = Cx::active_model().await;
    check("L49", &cast(chrono::Duration::minutes(30)));
    check("L50", &cast(chrono::Duration::hours(2)));
}

#[tokio::test]
async fn am__type__integer__test_casting_string_for_database() {
    let _cx = Cx::active_model().await;
    let serialize = |text: &str| cast::integer_serialize(text, LIMIT).unwrap();
    check("L55", &serialize("wibble"));
    check("L56", &serialize("5wibble"));
    check("L57", &serialize(" +5"));
    check("L58", &serialize(" -5"));
}

#[tokio::test]
async fn am__type__integer__test_casting_empty_string() {
    let _cx = Cx::active_model().await;
    check("L63", &cast(""));
    check("L64", &cast::integer_serialize("", LIMIT).unwrap());
    check("L65", &cast::integer(""));
}

#[tokio::test]
async fn am__type__integer__test_changed() {
    let _cx = Cx::active_model().await;
    let changed = |old: i64, new: i64, assigned: &str| {
        IntegerAttr::<i32>::changed_by(Some(&old), Some(&new), &assigned.into())
    };
    check("L71", &changed(0, 0, "wibble"));
    check("L72", &changed(5, 0, "wibble"));
    check("L73", &changed(5, 5, "5wibble"));
    check("L74", &changed(5, 5, "5"));
    check("L75", &changed(5, 5, "5.0"));
    check("L76", &changed(5, 5, "+5"));
    check("L77", &changed(5, 5, "+5.0"));
    check("L78", &changed(-5, -5, "-5"));
    check("L79", &changed(-5, -5, "-5.0"));
    let nil = None::<i64>;
    check(
        "L80",
        &IntegerAttr::<i32>::changed_by(None, None, &nil.into()),
    );
}

#[tokio::test]
async fn am__type__integer__test_values_below_int_min_value_are_out_of_range() {
    let _cx = Cx::active_model().await;
    check_err("L84", &serialize(-2_147_483_649));
}

#[tokio::test]
async fn am__type__integer__test_values_above_int_max_value_are_out_of_range() {
    let _cx = Cx::active_model().await;
    check_err("L90", &serialize(2_147_483_648));
}

#[tokio::test]
async fn am__type__integer__test_very_small_numbers_are_out_of_range() {
    let _cx = Cx::active_model().await;
    check_err(
        "L96",
        &serialize(-9_999_999_999_999_999_999_999_999_999_999),
    );
}

#[tokio::test]
async fn am__type__integer__test_very_large_numbers_are_out_of_range() {
    let _cx = Cx::active_model().await;
    check_err(
        "L102",
        &serialize(9_999_999_999_999_999_999_999_999_999_999),
    );
}

#[tokio::test]
async fn am__type__integer__test_normal_numbers_are_in_range() {
    let _cx = Cx::active_model().await;
    check("L109", &serialize(0));
    check("L110", &serialize(-1));
    check("L111", &serialize(1));
}

#[tokio::test]
async fn am__type__integer__test_int_max_value_is_in_range() {
    let _cx = Cx::active_model().await;
    check("L115", &serialize(2_147_483_647));
}

#[tokio::test]
async fn am__type__integer__test_int_min_value_is_in_range() {
    let _cx = Cx::active_model().await;
    check("L119", &serialize(-2_147_483_648));
}

#[tokio::test]
async fn am__type__integer__test_columns_with_a_larger_limit_have_larger_ranges() {
    let _cx = Cx::active_model().await;
    let serialize = |number: i128| -> loco_orm::Result<i64> {
        cast::integer_in_range(number, 8).map_err(cast::RangeError::into_error)
    };
    check("L125", &serialize(9_223_372_036_854_775_807));
    check("L126", &serialize(-9_223_372_036_854_775_808));
    check_err(
        "L127",
        &serialize(-9_999_999_999_999_999_999_999_999_999_999),
    );
    check_err(
        "L130",
        &serialize(9_999_999_999_999_999_999_999_999_999_999),
    );
}

/// What a write of the attribute runs on the value the model holds.
#[tokio::test]
async fn am__type__integer__test_serialize_cast_value_enforces_range() {
    let _cx = Cx::active_model().await;
    let serialize = |value: i64| {
        IntegerAttr::<i32>::try_serialize(&value).map_err(|message| {
            loco_orm::Error::ValueOutOfRange {
                column: None,
                message,
            }
        })
    };
    check_err("L138", &serialize(-2_147_483_649));
    check_err("L142", &serialize(2_147_483_648));
}

#[tokio::test]
async fn am__type__integer__test_long_strings_are_truncated_before_being_cast() {
    let _cx = Cx::active_model().await;
    check("L171", &cast("1".repeat(17)));
}

#[tokio::test]
async fn am__type__integer__test_strings_within_the_byte_cap_are_cast_normally() {
    let _cx = Cx::active_model().await;
    check("L177", &cast("1234567890123456"));
    check("L179", &cast("42-some-slug"));
}
