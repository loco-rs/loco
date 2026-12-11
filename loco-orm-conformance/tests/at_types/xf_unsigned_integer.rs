//! `type/unsigned_integer_test.rb` (D2531): `UnsignedInteger` is a type of its own, not MySQL's;
//! Rails records it on SQLite and PostgreSQL. `cast::unsigned_integer_serialize` is its `serialize`.
use loco_orm::types::cast::unsigned_integer_serialize;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn type__unsigned_integer__test_unsigned_int_max_value_is_in_range() {
    let _cx = Cx::new(&[]).await;
    check("L9", &unsigned_integer_serialize(4_294_967_295, 4).unwrap());
}

#[tokio::test]
async fn type__unsigned_integer__test_minus_value_is_out_of_range() {
    let _cx = Cx::new(&[]).await;
    check_err("L13", &unsigned_integer_serialize(-1, 4));
}

#[tokio::test]
async fn type__unsigned_integer__test_serialize_cast_value_enforces_range() {
    let _cx = Cx::new(&[]).await;
    check_err("L21", &unsigned_integer_serialize(-1, 4));
    check_err("L25", &unsigned_integer_serialize(4_294_967_296, 4));
}
