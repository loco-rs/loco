//! `arel/visitors/sqlite_test.rb`: nodes compiled by the SQLite visitor.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__visitors__sqlite__test_does_not_support_locking() {
    let cx = Cx::arel().await;
    // Rails compiles the lock to `""` on SQLite and `FOR UPDATE` on PostgreSQL. loco-orm
    // renders the clause as nothing on SQLite (SPEC §4.8): there the oracle checks that
    // the statement ran with no lock clause, and on PostgreSQL it matches `FOR UPDATE`.
    let (rows, sql) = capture(User::query().lock().all().on(cx.db())).await;
    rows.expect("locked select");
    check_sql("L25", &sql);
}

#[tokio::test]
async fn arel__visitors__sqlite__test_nodes_isnotdistinctfrom_should_construct_a_valid_generic_sql_statement(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from("Aaron Patterson"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L13", &sql);
}

#[tokio::test]
async fn arel__visitors__sqlite__test_nodes_isnotdistinctfrom_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from(None::<String>));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L13", &sql);
}

#[tokio::test]
async fn arel__visitors__sqlite__test_nodes_isdistinctfrom_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_distinct_from(None::<String>));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L13", &sql);
}

#[tokio::test]
async fn arel__visitors__sqlite__test_nodes_isnotdistinctfrom_should_handle_column_names_on_both_sides(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::first_name.is_not_distinct_from(User::last_name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L13", &sql);
}

#[tokio::test]
async fn arel__visitors__sqlite__test_nodes_isdistinctfrom_should_handle_column_names_on_both_sides(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::first_name.is_distinct_from(User::last_name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L13", &sql);
}

/// A statement with an offset and no limit: `LIMIT -1 OFFSET 1` on SQLite.
#[tokio::test]
async fn arel__visitors__sqlite__test_defaults_limit_to_1() {
    let cx = Cx::arel().await;
    let q = loco_orm::raw::select_text().offset(1);
    // Rails' test reads the SQLite visitor, so the statement is compiled for SQLite in both runs.
    let sql = Sql::of(&q, loco_orm::Dialect::Sqlite);
    check("L20", &sql.statements[0]);
    let _ = cx;
}
