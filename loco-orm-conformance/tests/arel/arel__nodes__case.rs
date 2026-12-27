//! `arel/nodes/case_test.rb`: equality of `CASE` nodes, compared by their compiled SQL (D3538).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

fn distinct(texts: &[String]) -> usize {
    texts
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

/// What stands between `before` and `after` in the compiled `SELECT` of a `CASE`, without its quotes.
fn part(sql: &str, before: &str, after: &str) -> String {
    let (_, rest) = sql.split_once(before).unwrap();
    let (part, _) = rest.split_once(after).unwrap();
    part.trim_matches('\'').to_owned()
}

#[tokio::test]
async fn arel__nodes__case__test_case_initialize_sets_case_expression_from_first_argument() {
    let cx = Cx::arel().await;
    // `Case.new("foo").case`: the operand of `CASE`.
    let q = loco_orm::sql::select(
        case_of(loco_orm::sql::val("foo".to_owned()))
            .when("a".to_owned(), 1_i64)
            .otherwise(0_i64),
    );
    let sql = q.to_sql_inline(cx.db().dialect()).unwrap();
    check("L13", &part(&sql, "CASE ", " WHEN"));
}

#[tokio::test]
async fn arel__nodes__case__test_case_initialize_sets_default_case_from_second_argument() {
    let cx = Cx::arel().await;
    // `Case.new(nil, "bar").default`: what `ELSE` gives.
    let q = User::query().select(case().when(User::name.eq("a"), "foo").otherwise("bar"));
    let sql = q.to_sql_inline(cx.db().dialect()).unwrap();
    check("L19", &part(&sql, "ELSE ", " END"));
}

#[tokio::test]
async fn arel__nodes__case__test_case_equality_is_equal_with_equal_ivars() {
    let cx = Cx::arel().await;
    // two cases with equal expression, conditions and default are one
    let sql = |operand: &'static str| {
        let q = User::query().select(case_of(User::name).when(operand, 1_i64).otherwise(0_i64));
        q.to_sql_inline(cx.db().dialect()).unwrap()
    };
    check("L61", &distinct(&[sql("foo"), sql("foo")]));
}

#[tokio::test]
async fn arel__nodes__case__test_case_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // two cases whose conditions differ are two
    let sql = |operand: &'static str| {
        let q = User::query().select(case_of(User::name).when(operand, 1_i64).otherwise(0_i64));
        q.to_sql_inline(cx.db().dialect()).unwrap()
    };
    check("L80", &distinct(&[sql("foo"), sql("bar")]));
}
