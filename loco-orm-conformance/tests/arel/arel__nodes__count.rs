//! `arel/nodes/count_test.rb`: `Nodes::Count` compiled on its own. A port puts the
//! count in a `HAVING` and compares the recorded fragment.

use loco_orm_conformance::arel::{Named, User};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__count__test_eq_should_compare_the_count() {
    let cx = Cx::arel().await;
    let q = User::query()
        .group(User::id)
        .having(count_of(User::id).eq(2_i64))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    // `COUNT("users"."id") = 2` inside `HAVING`; the 2 is bound.
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__nodes__count__test_as_should_alias_the_count() {
    let cx = Cx::arel().await;
    let q = User::query().select(count_of(User::id).as_(Named::foo));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L9", &sql);
}
