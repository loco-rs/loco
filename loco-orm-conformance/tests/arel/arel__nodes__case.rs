//! `arel/nodes/case_test.rb`: equality of `CASE` nodes, compared by their compiled SQL (D3538).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

fn distinct(texts: &[String]) -> usize {
    texts
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

#[tokio::test]
async fn arel__nodes__case__test_case_equality_is_equal_with_equal_ivars() {
    let cx = Cx::arel().await;
    // two cases with equal expression, conditions and default are one
    let sql = |operand: &'static str| {
        let q = User::query().select(case_of(User::name).when(operand, 1_i64).otherwise(0_i64));
        q.to_sql_with_binds(cx.db().dialect()).unwrap().0
    };
    check("L61", &distinct(&[sql("foo"), sql("foo")]));
}

#[tokio::test]
async fn arel__nodes__case__test_case_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // two cases whose conditions differ are two
    let sql = |operand: &'static str| {
        let q = User::query().select(case_of(User::name).when(operand, 1_i64).otherwise(0_i64));
        q.to_sql_with_binds(cx.db().dialect()).unwrap().0
    };
    check("L80", &distinct(&[sql("foo"), sql("bar")]));
}
