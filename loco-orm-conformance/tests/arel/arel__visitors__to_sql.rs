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

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_float() {
    let cx = Cx::arel().await;
    let q = Product::filter(Product::price.eq(Decimal::new(214, 2))).select(Product::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_date() {
    let cx = Cx::arel().await;
    // Rails compares with `Date.today` and inlines it. The oracle's trace was recorded
    // on 2026-12-02, and the bound value must equal that literal (D73).
    let day = Date::from_ymd_opt(2026, 12, 2).expect("date");
    let q = User::filter(User::created_at.eq(day)).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().order_by(User::id.desc()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_first_reversed(
) {
    let cx = Cx::arel().await;
    let q = User::query()
        .order_by(User::id.desc().nulls_first())
        .reverse_order()
        .select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let ids = [1, 2, 3].map(Id::<User>::new);
    let q = User::filter(User::id.in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_should_return_1_0_when_empty_right_which_is_always_false(
) {
    let cx = Cx::arel().await;
    let none: [Id<User>; 0] = [];
    // A constant condition is dropped from `WHERE`; projecting it keeps it in the SQL.
    let q = User::query().select(User::id.in_list(none));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_can_handle_ranges_bounded_by_infinity(
) {
    let cx = Cx::arel().await;
    let id = Id::<User>::new;
    // `1..Infinity`, `-Infinity..3`, `-Infinity...3`, `-Infinity..Infinity`.
    for cond in [
        User::id.ge(id(1)),
        User::id.le(id(3)),
        User::id.lt(id(3)),
        Cond::always(),
    ] {
        let (rows, sql) = capture(User::query().select(cond).all(cx.db())).await;
        rows.expect("query");
        check_sql("L18", &sql);
    }
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_addition(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::price + Decimal::new(6, 0));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_subtraction(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::price - Decimal::new(7, 0));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let ids = [1, 2, 3].map(Id::<User>::new);
    let q = User::filter(User::id.not_in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_should_return_1_1_when_empty_right_which_is_always_true(
) {
    let cx = Cx::arel().await;
    let none: [Id<User>; 0] = [];
    let q = User::query().select(User::id.not_in_list(none));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_three_dot_ranges() {
    let cx = Cx::arel().await;
    let outside = User::id.lt(Id::<User>::new(1)) | User::id.ge(Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(outside).select(User::id).all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_ranges_bounded_by_infinity(
) {
    let cx = Cx::arel().await;
    let id = Id::<User>::new;
    // `not_between 1..Infinity`, `-Infinity..3`, `-Infinity...3`, `-Infinity..Infinity`.
    for cond in [
        User::id.lt(id(1)),
        User::id.gt(id(3)),
        User::id.ge(id(3)),
        Cond::never(),
    ] {
        let (rows, sql) = capture(User::query().select(cond).all(cx.db())).await;
        rows.expect("query");
        check_sql("L18", &sql);
    }
}
