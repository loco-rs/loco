//! `arel/visitors/postgres_test.rb`: nodes compiled by the PostgreSQL visitor.
//! Rails ran these on PostgreSQL only; on SQLite the trace has no SQL and the
//! oracle skips.

use loco_orm_conformance::arel::{name_does_not_match, name_matches, Product, User};
use loco_orm::model;
use loco_orm_conformance::prelude::*;

/// The derived table `bar` of `Arel::Nodes::Lateral.new(subquery.as("bar"))`: its one column, `id`.
#[model(table = "bar", key = none)]
pub struct Bar {
    pub id: Id<User>,
}

#[tokio::test]
async fn arel__visitors__postgres__test_locking_defaults_to_for_update() {
    let cx = Cx::arel().await;
    // On SQLite the clause renders as nothing, as in Rails, and the oracle checks that.
    let (rows, sql) = capture(User::query().for_update().all(cx.db())).await;
    rows.expect("locked select");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_locking_allows_a_custom_string_to_be_used_as_a_lock() {
    let cx = Cx::arel().await;
    // Rails passes the string "FOR SHARE"; the typed builder spells it `for_share`.
    let (rows, sql) = capture(User::query().for_share().all(cx.db())).await;
    rows.expect("locked select");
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

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_isnotdistinctfrom_should_construct_a_valid_generic_sql_statement(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from("Aaron Patterson"));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_matches("foo%"));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_can_handle_escape() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_matches(LikePattern::new("foo!%").escape('!')));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_does_not_match("foo%"));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_can_handle_escape() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_does_not_match(LikePattern::new("foo!%").escape('!')));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

/// `users.id IN (SELECT id FROM users WHERE <cond>)`; Arel projects the bare name.
async fn id_in_users_where(cond: Cond<User>) {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.in_query(User::filter(cond).select(User::id))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_can_handle_subqueries() {
    id_in_users_where(name_matches("foo%")).await;
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_can_handle_subqueries() {
    id_in_users_where(name_does_not_match("foo%")).await;
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_infixoperation_should_handle_overlaps() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    let q = Product::filter(Product::tags.overlaps(["foo", "bar", "baz"])).select(Product::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_infixoperation_should_handle_contains() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    let doc = Json(serde_json::json!({"foo": "bar"}));
    let q = Product::filter(Product::metadata.contains(doc)).select(Product::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

/// `Nodes::Lateral.new(subquery)`: `LATERAL (SELECT id FROM users WHERE users.name ILIKE 'foo%')`.
/// The typed join names the derived table, so the statement carries `AS "bar"` after the parens.
#[tokio::test]
async fn arel__visitors__postgres__test_encloses_lateral_queries_in_parens() {
    let cx = Cx::arel().await;
    let sub = User::filter(name_matches("foo%")).select(User::id);
    let q = User::query()
        .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(User::id))
        .select(User::id);
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L15", &sql);
}

/// `Nodes::Lateral.new(subquery.as("bar"))`: `LATERAL (..) bar`.
#[tokio::test]
async fn arel__visitors__postgres__test_produces_lateral_queries_with_alias() {
    let cx = Cx::arel().await;
    let sub = User::filter(name_matches("foo%")).select(User::id);
    let q = User::query()
        .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(User::id))
        .select(User::id);
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L15", &sql);
}
