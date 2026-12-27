//! `adapters/postgresql/type_lookup_test.rb` (D2738): the type map looks a type up by OID: array delimiters, and an
//! array or range of integers keeping its subtype's limit.
use loco_orm_conformance::oracle::{check_err, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn lookup(db: &Db, oid: u32) -> loco_orm::reflect::PgType {
    db.schema()
        .pg_type(oid)
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("no type {oid}"))
}

#[tokio::test]
async fn adapters__postgresql__type_lookup__test_array_delimiters_are_looked_up_correctly() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let box_array = lookup(cx.db(), 1020).await;
    let int_array = lookup(cx.db(), 1007).await;
    check("L14", &box_array.delimiter().to_string());
    check("L15", &int_array.delimiter().to_string());
}

const BIG: i64 = 123_456_789_123_456_789;

#[tokio::test]
async fn adapters__postgresql__type_lookup__test_array_types_correctly_respect_registration_of_subtypes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let int_array = lookup(cx.db(), 1007).await;
    let bigint_array = lookup(cx.db(), 1016).await;
    check_err("L23", &int_array.serialize_integer_array(&[BIG]));
    check(
        "L24",
        &bigint_array.serialize_integer_array(&[BIG]).unwrap(),
    );
}

#[tokio::test]
async fn adapters__postgresql__type_lookup__test_range_types_correctly_respect_registration_of_subtypes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let int_range = lookup(cx.db(), 3904).await;
    let bigint_range = lookup(cx.db(), 3926).await;
    check_err("L32", &int_range.serialize_integer_range(0, BIG, false));
    check(
        "L33",
        &bigint_range.serialize_integer_range(0, BIG, false).unwrap(),
    );
}
