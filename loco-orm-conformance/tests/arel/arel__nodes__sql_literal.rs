//! `arel/nodes/sql_literal_test.rb` (unit XP, D3512): `Arel.sql(text)` / `SqlLiteral.new(text)` is
//! `sql::raw_expr::<T>(text)`, an expression of a declared type. Rails compiles the node alone; the
//! port puts it in a statement over `users` (not run: `foo` and `*` name nothing there) and the
//! oracle matches the fragment inside it.

use loco_orm::sql::{count_distinct, count_of, raw_expr};
use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Sql;

fn statement(cx: &Cx, q: &impl loco_orm_conformance::sql::Renders) -> Sql {
    Sql::of(q, cx.db().dialect())
}

#[tokio::test]
async fn arel__nodes__sql_literal__test_count_makes_a_count_node() {
    let cx = Cx::arel().await;
    // `SqlLiteral.new("*").count`
    let q = User::query().select(count_of(raw_expr::<i64>("*")));
    check_sql("L14", &statement(&cx, &q));
}

#[tokio::test]
async fn arel__nodes__sql_literal__test_count_makes_a_distinct_node() {
    let cx = Cx::arel().await;
    // `SqlLiteral.new("*").count true`
    let q = User::query().select(count_distinct(raw_expr::<i64>("*")));
    check_sql("L14", &statement(&cx, &q));
}

#[tokio::test]
async fn arel__nodes__sql_literal__test_equality_makes_an_equality_node() {
    let cx = Cx::arel().await;
    // `SqlLiteral.new("foo").eq(1)`
    let q = User::filter(raw_expr::<i64>("foo").eq(1_i64)).select(User::id);
    check_sql("L14", &statement(&cx, &q));
}

#[tokio::test]
async fn arel__nodes__sql_literal__test_grouped_or_equality_makes_a_grouping_node_with_an_or_node()
{
    let cx = Cx::arel().await;
    // `SqlLiteral.new("foo").eq_any([1, 2])`
    let q = User::filter(Cond::any_of(
        [1_i64, 2].map(|n| raw_expr::<i64>("foo").eq(n)),
    ))
    .select(User::id);
    check_sql("L14", &statement(&cx, &q));
}

#[tokio::test]
async fn arel__nodes__sql_literal__test_grouped_and_equality_makes_a_grouping_node_with_an_and_node(
) {
    let cx = Cx::arel().await;
    // `SqlLiteral.new("foo").eq_all([1, 2])`
    let q = User::filter(Cond::all_of(
        [1_i64, 2].map(|n| raw_expr::<i64>("foo").eq(n)),
    ))
    .select(User::id);
    check_sql("L14", &statement(&cx, &q));
}

#[tokio::test]
async fn arel__nodes__sql_literal__test_sql_makes_a_sql_literal_node() {
    let cx = Cx::arel().await;
    // `Arel.sql "foo"` is a `SqlLiteral`: the text goes into a statement as written, not as a bound value
    // or a quoted name.
    let q = loco_orm::sql::select(raw_expr::<i64>("foo"));
    let sql = Sql::of(&q, cx.db().dialect());
    let written = sql.statements[0].contains("SELECT foo") && sql.binds_of(0).is_empty();
    check_held("L20", &["assert_kind_of"], written);
}
