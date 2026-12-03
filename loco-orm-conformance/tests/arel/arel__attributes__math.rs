//! `arel/attributes/math_test.rb`: aggregates and attributes under `*` and `/`.
//! Each test compiles the product, then the quotient, on one line (`L25`, `L25`).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__attributes__math__test_maximum_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let two = || Id::<User>::new(2);
    let (rows, sql) = capture(User::query().select(max(User::id) * two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L25", &sql);
    let (rows, sql) = capture(User::query().select(max(User::id) / two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L25", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_count_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) * 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L18", &sql);
    let (rows, sql) = capture(
        User::query()
            .select(count_of(User::id) / 2_i64)
            .all(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__attributes__math__test_minimum_should_be_compatible_with_math_operator() {
    let cx = Cx::arel().await;
    let two = || Id::<User>::new(2);
    let (rows, sql) = capture(User::query().select(min(User::id) * two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L32", &sql);
    let (rows, sql) = capture(User::query().select(min(User::id) / two()).all(cx.db())).await;
    rows.expect("query");
    check_sql("L32", &sql);
}
