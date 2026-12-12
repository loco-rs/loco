//! `type/unsigned_integer_test.rb`: `UnsignedInteger.new` is `loco_orm::types::cast::unsigned_integer_serialize`
//! (4 bytes). Rails' `ActiveModel::RangeError` is `Error::ValueOutOfRange`.
use loco_orm::types::cast::unsigned_integer_serialize;
use loco_orm::Error;
use loco_orm_conformance::prelude::*;

fn serialize(value: i128) -> loco_orm::Result<u64> {
    unsigned_integer_serialize(value, 4).map_err(|e| Error::ValueOutOfRange {
        column: None,
        message: e.0,
    })
}

#[tokio::test]
async fn type__unsigned_integer__test_unsigned_int_max_value_is_in_range() {
    let _cx = Cx::new(&[]).await;
    check("L9", &serialize(4_294_967_295));
}

#[tokio::test]
async fn type__unsigned_integer__test_minus_value_is_out_of_range() {
    let _cx = Cx::new(&[]).await;
    check("L13", &serialize(-1));
}

#[tokio::test]
async fn type__unsigned_integer__test_serialize_cast_value_enforces_range() {
    let _cx = Cx::new(&[]).await;
    // `serialize_cast_value` is the same range check as `serialize` (one function here).
    check("L21", &serialize(-1));
    check("L25", &serialize(4_294_967_296));
}
