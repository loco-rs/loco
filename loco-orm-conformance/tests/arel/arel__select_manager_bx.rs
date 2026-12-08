//! `arel/select_manager_test.rb`, unit BX (D236) and MS (D247): the rows that read from a subselect
//! under an alias. `can make a subselect` is `Query::<Foo>::derived(Zomg::query().select(..))`
//! (D247), compared through the `derived-alias-names` reason; the other two rows stay gapped
//! (`from-alias-literal`, `join-subquery-alias`, see GAPS-PP).

use loco_orm::model;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

/// `zomg(name)`: `SELECT * FROM zomg` of the test.
#[model(table = "zomg", key = none)]
pub struct Zomg {
    pub name: Option<String>,
}

/// The derived table `foo` of `manager.as(Arel.sql("foo"))`: one column, `name`.
#[model(table = "foo", key = none)]
pub struct Foo {
    pub name: Option<String>,
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_as_can_make_a_subselect() {
    let cx = Cx::arel().await;
    // `SELECT name FROM (SELECT * FROM zomg) foo`
    let q = Query::<Foo>::derived(Zomg::query().select(Zomg::name)).select(Foo::name);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L71", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_from_should_support_any_ast() {
    if gap("from-alias-literal") {
        return;
    }
    unreachable!("known gap: from-alias-literal");
}

#[tokio::test]
async fn arel__select_manager__test_joins_can_have_a_non_table_alias_as_relation_name() {
    if gap("join-subquery-alias") {
        return;
    }
    unreachable!("known gap: join-subquery-alias");
}
