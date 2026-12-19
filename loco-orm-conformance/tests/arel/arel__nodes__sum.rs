//! `arel/nodes/sum_test.rb`: `Nodes::Sum` aliased and ordered.

use loco_orm_conformance::arel::{Named, User};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__sum__test_order_should_order_the_sum() {
    let cx = Cx::arel().await;
    let q = User::query()
        .order(sum(User::id.raw()).desc())
        .select(sum(User::id.raw()));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L30", &sql);
}

#[tokio::test]
async fn arel__nodes__sum__test_as_should_alias_the_sum() {
    let cx = Cx::arel().await;
    let q = User::query().select(sum(User::id.raw()).as_(Named::foo));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L9", &sql);
}
