//! `arel/nodes/homogeneous_in_test.rb` (unit XE, D2400): the node alone is a typed `IN` list inside a
//! query; the oracle matches the recorded fragment in the captured statement.
use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__homogeneous_in__test_in() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.in_list(["Bobby", "Robert"])).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L12", &sql);
}
