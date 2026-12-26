//! `arel/nodes/equality_test.rb` (unit XE, D2400).
use loco_orm_conformance::arel::User;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__nodes__equality__test_backwards_compat_to_sql_takes_an_engine() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L23", &sql);
    unchecked(
        "L24",
        &["assert_equal"],
        "how often the connection's quoting methods are called; loco-orm has no such hook",
    );
}
