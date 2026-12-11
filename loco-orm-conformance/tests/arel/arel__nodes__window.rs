//! `arel/nodes/window_test.rb`: equality of windows. Rails compares the nodes by their instance variables
//! (`array.uniq.size`); a port compares the SQL each window compiles to, as the coordinator ruled for node
//! equality: equal windows compile to the same text, windows that differ compile to different text.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

/// The statement `row_number() OVER <window>` over `users`, as text.
fn compiled(cx: &Cx, window: Window<User>) -> String {
    let q = User::query().select(row_number().over(window));
    q.to_sql_with_binds(cx.db().dialect()).unwrap().0
}

fn distinct(texts: &[String]) -> usize {
    texts
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

#[tokio::test]
async fn arel__nodes__window__test_equality_is_equal_with_equal_ivars() {
    let cx = Cx::arel().await;
    // two windows with equal orders, partitions and frame are one
    let a = compiled(
        &cx,
        Window::new()
            .partition_by(User::id)
            .order_by(User::id.asc())
            .frame(Frame::rows_from(Bound::Preceding(3))),
    );
    let b = compiled(
        &cx,
        Window::new()
            .partition_by(User::id)
            .order_by(User::id.asc())
            .frame(Frame::rows_from(Bound::Preceding(3))),
    );
    check("L19", &distinct(&[a, b]));
}

#[tokio::test]
async fn arel__nodes__window__test_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // two windows whose frames differ are two
    let a = compiled(
        &cx,
        Window::new()
            .partition_by(User::id)
            .order_by(User::id.asc())
            .frame(Frame::rows_from(Bound::Preceding(3))),
    );
    let b = compiled(
        &cx,
        Window::new()
            .partition_by(User::id)
            .order_by(User::id.asc())
            .frame(Frame::rows_from(Bound::Preceding(4))),
    );
    check("L32", &distinct(&[a, b]));
}

#[tokio::test]
async fn arel__nodes__window__test_namedwindow_equality_is_equal_with_equal_ivars() {
    let cx = Cx::arel().await;
    // two named windows with the same name are one
    let a = compiled(&cx, Window::named("foo"));
    let b = compiled(&cx, Window::named("foo"));
    check("L49", &distinct(&[a, b]));
}

#[tokio::test]
async fn arel__nodes__window__test_namedwindow_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // two named windows with different names are two
    let a = compiled(&cx, Window::named("foo"));
    let b = compiled(&cx, Window::named("bar"));
    check("L62", &distinct(&[a, b]));
}

#[tokio::test]
async fn arel__nodes__window__test_currentrow_equality_is_equal_to_other_current_row_nodes() {
    let cx = Cx::arel().await;
    // `CurrentRow` is equal to other `CurrentRow`
    let a = compiled(
        &cx,
        Window::new().frame(Frame::rows_from(Bound::CurrentRow)),
    );
    let b = compiled(
        &cx,
        Window::new().frame(Frame::rows_from(Bound::CurrentRow)),
    );
    check("L71", &distinct(&[a, b]));
}

#[tokio::test]
async fn arel__nodes__window__test_currentrow_equality_is_not_equal_with_other_nodes() {
    let cx = Cx::arel().await;
    // `CurrentRow` is not equal to another bound
    let a = compiled(
        &cx,
        Window::new().frame(Frame::rows_from(Bound::CurrentRow)),
    );
    let b = compiled(
        &cx,
        Window::new().frame(Frame::rows_from(Bound::Preceding(1))),
    );
    check("L76", &distinct(&[a, b]));
}
