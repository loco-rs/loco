//! `arel/delete_manager_test.rb`: `DeleteManager` statements, ported as
//! `Query::delete_all` (an unfiltered delete needs `all_rows()`).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__delete_manager__test_from_uses_from() {
    let cx = Cx::arel().await;
    let (n, sql) = capture(User::query().all_rows().delete_all(cx.db())).await;
    n.expect("delete");
    check_sql("L21", &sql);
}

#[tokio::test]
async fn arel__delete_manager__test_where_uses_where_values() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10)));
    let (n, sql) = capture(q.delete_all(cx.db())).await;
    n.expect("delete");
    check_sql("L37", &sql);
}
