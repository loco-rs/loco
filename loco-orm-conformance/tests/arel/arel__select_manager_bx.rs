//! `arel/select_manager_test.rb`, unit BX (D236): the rows that read from a subselect under an
//! arbitrary alias or over a literal table name. A typed query reads one model's table, and
//! `from_query` aliases the derived table as that table (`from-alias-literal`,
//! `join-subquery-alias`).

use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_as_can_make_a_subselect() {
    if gap("from-alias-literal") {
        return;
    }
    unreachable!("known gap: from-alias-literal");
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
