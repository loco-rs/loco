//! `arel/table_test.rb`. Most rows project nothing (`SELECT FROM`): na(R12), D66.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__table__test_take_should_add_a_limit() {
    let cx = Cx::arel().await;
    // `SELECT *` (D74 `star-vs-columns`); the limit is bound.
    let (rows, sql) = capture(User::query().limit(1).all(cx.db())).await;
    rows.expect("query");
    check_sql("L148", &sql);
}
