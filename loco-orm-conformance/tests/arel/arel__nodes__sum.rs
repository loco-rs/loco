//! `arel/nodes/sum_test.rb`: `Nodes::Sum` aliased and ordered.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__sum__test_order_should_order_the_sum() {
    let cx = Cx::arel().await;
    let q = User::query()
        .order_by(sum(User::id.raw()).desc())
        .select(sum(User::id.raw()));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L30", &sql);
}
