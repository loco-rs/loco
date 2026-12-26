//! `arel/nodes/over_test.rb`: `COUNT(..) OVER (..)`.

use loco_orm_conformance::arel::{Named, User, Windowed};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__over__test_with_no_expression_should_use_empty_definition() {
    let cx = Cx::arel().await;
    let q = User::query().select(count_of(User::id).over(Window::new()));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L36", &sql);
}

#[tokio::test]
async fn arel__nodes__over__test_with_expression_should_use_definition_in_sub_expression() {
    let cx = Cx::arel().await;
    let q =
        Windowed::query().select(count_of(Windowed::id).over(Window::new().order(Windowed::foo)));
    // No `foo` column in the `FakeRecord` schema: compiled and captured only.
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L46", &sql);
}

#[tokio::test]
async fn arel__nodes__over__test_as_should_alias_the_expression() {
    let cx = Cx::arel().await;
    let q = User::query().select(count_of(User::id).over(Window::new()).as_(Named::foo));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L9", &sql);
}

#[tokio::test]
async fn arel__nodes__over__test_with_literal_should_reference_the_window_definition_by_name() {
    let cx = Cx::arel().await;
    let q = User::query().select(count_of(User::id).over(Window::named("foo")));
    // `foo` names no window the statement defines: compiled and captured only.
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__nodes__over__test_with_sql_literal_should_reference_the_window_definition_by_name() {
    let cx = Cx::arel().await;
    // `Arel.sql("foo")` is written as given, not quoted.
    let q = User::query().select(count_of(User::id).over(Window::named_unquoted("foo")));
    // `foo` names no window the statement defines: compiled and captured only.
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L27", &sql);
}
