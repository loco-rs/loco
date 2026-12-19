//! Unit HB (D218): `relation/delete_all_test.rb`, the habtm row.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::assoc::h1;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__delete_all__test_delete_all_return_value_ignores_cascades() {
    let cx = Cx::new(&[
        "authors",
        "author_addresses",
        "comments",
        "posts",
        "pets",
        "toys",
        "cpk_orders",
        "cpk_order_agreements",
    ])
    .await;
    let tx = cx.tx().await;
    let student = h1::Student::new()
        .set(h1::Student::name, "Ruy Rocha")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let lesson = h1::Lesson::new()
        .set(h1::Lesson::name, "Anything Possible")
        .create()
        .on(&tx)
        .await
        .unwrap();
    student
        .assoc(h1::Student::lessons)
        .push(&lesson)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L46",
        &h1::Student::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap(),
    );
}
