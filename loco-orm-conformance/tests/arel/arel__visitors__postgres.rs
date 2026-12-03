//! `arel/visitors/postgres_test.rb`: nodes compiled by the PostgreSQL visitor.
//! Rails ran these on PostgreSQL only; on SQLite the trace has no SQL and the
//! oracle skips.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__visitors__postgres__test_locking_defaults_to_for_update() {
    let cx = Cx::arel().await;
    // On SQLite loco-orm refuses the lock (`Error::Unsupported`) and the oracle
    // skips, so the result is not unwrapped.
    let (_rows, sql) = capture(User::query().for_update().all(cx.db())).await;
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_locking_allows_a_custom_string_to_be_used_as_a_lock() {
    let cx = Cx::arel().await;
    // Rails passes the string "FOR SHARE"; the typed builder spells it `for_share`.
    let (_rows, sql) = capture(User::query().for_share().all(cx.db())).await;
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_should_know_how_to_visit_case_sensitive() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.like("foo%")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_should_know_how_to_visit_case_sensitive()
{
    let cx = Cx::arel().await;
    let q = User::filter(User::name.not_like("foo%")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}
