//! `arel/nodes/filter_test.rb`: `COUNT(..) FILTER (WHERE ..)`, aliased and windowed.

use loco_orm_conformance::arel::{Named, User, Windowed};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__filter__test_filter_should_add_filter_to_expression() {
    let cx = Cx::arel().await;
    let q =
        User::query().select(count_of(User::id).filter(User::income.ge(Decimal::new(40_000, 0))));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L11", &sql);
}

#[tokio::test]
async fn arel__nodes__filter__test_filter_over_should_reference_the_window_definition_by_name() {
    let cx = Cx::arel().await;
    let q = Windowed::query().select(
        count_of(Windowed::id)
            .filter(Windowed::income.ge(Decimal::new(40_000, 0)))
            .over(Window::new().partition_by(Windowed::year)),
    );
    // The `FakeRecord` schema has no `year` column: the statement is compiled and
    // captured, its execution error is not what Arel's test is about.
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L29", &sql);
}

#[tokio::test]
async fn arel__nodes__filter__test_filter_as_should_alias_the_expression() {
    let cx = Cx::arel().await;
    let q = User::query().select(
        count_of(User::id)
            .filter(User::income.ge(Decimal::new(40_000, 0)))
            .as_(Named::rich_users_count),
    );
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L19", &sql);
}
