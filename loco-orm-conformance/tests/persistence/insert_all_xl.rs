//! `insert_all_test.rb` rows reopened in the sprint (XL).
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::ck::CkCart;
use loco_orm_conformance::prelude::*;

/// `Cart.insert_all [{ id: 2, shop_id: 1, title: "My cart" }]` and `upsert_all`: the key is composite, and no unique
/// index covers `id` alone, so Rails raises `ArgumentError` ("No unique index found for id") before any statement.
#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_raises_when_no_unique_index_found_for_composite_primary_key(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let row = || {
        CkCart::new()
            .set(CkCart::id, 2)
            .set(CkCart::shop_id, 1)
            .set(CkCart::title, "My cart")
    };
    let inserted = CkCart::upsert_all([row()])
        .on_conflict(CkCart::id)
        .ignore()
        .run()
        .on(&tx)
        .await;
    check_err("L297", &inserted);
    let message = |r: &Result<u64>| match r {
        Err(loco_orm::Error::Configuration(m)) => Some(m.clone()),
        _ => None,
    };
    check("L300", &message(&inserted));
    let upserted = CkCart::upsert_all([row()])
        .on_conflict(CkCart::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await;
    check_err("L302", &upserted);
    check("L305", &message(&upserted));
}
