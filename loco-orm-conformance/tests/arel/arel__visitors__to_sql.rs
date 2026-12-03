//! `arel/visitors/to_sql_test.rb`: single nodes compiled by the generic visitor.
//! Rails records the node alone, so a port puts it in a query and the oracle
//! matches the fragment inside the captured statement.

use loco_orm_conformance::arel::{Product, User};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_equality_should_escape_strings() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.eq("Aaron Patterson")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_first()
{
    let cx = Cx::arel().await;
    let q = User::query()
        .order_by(User::id.desc().nulls_first())
        .select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_last_reversed(
) {
    let cx = Cx::arel().await;
    let q = User::query()
        .order_by(User::id.desc().nulls_last())
        .reverse_order()
        .select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_can_handle_three_dot_ranges() {
    let cx = Cx::arel().await;
    let range = User::id.ge(Id::<User>::new(1)) & User::id.lt(Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(range).select(User::id).all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_two_dot_ranges() {
    let cx = Cx::arel().await;
    let outside = User::id.lt(Id::<User>::new(1)) | User::id.gt(Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(outside).select(User::id).all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_division(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::price / Decimal::new(5, 0));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}
