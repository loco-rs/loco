//! Rows that compare a relation's `where_clause` (unit XP, D3521). XK's recording writes the clause as
//! `{"__where_clause": "<predicate SQL>"}`; here the clause is the `WHERE` text of the query, bound
//! values as `?` (Rails' `BindParam`), and `<>` read as Rails' `!=` (the closed reason `not-equal-spelling`).

use loco_orm::Clause;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(table = "posts")]
pub struct WcPost {
    pub id: Id<WcPost>,
    pub title: String,
    pub author_id: i64,
}

#[model(table = "developers")]
pub struct WcDev {
    pub id: Id<WcDev>,
    pub name: String,
}

/// The `WHERE` text of `q` the way Rails prints `where_clause.ast`: empty without one.
fn clause<M: loco_orm::__private::Model>(q: &Query<M>, cx: &Cx) -> Value {
    let (sql, _) = q.to_sql_with_binds(cx.db().dialect()).unwrap();
    let text = sql
        .split_once(" WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or_default();
    let text = text.replace("<>", "!=");
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // `$1` (PostgreSQL's placeholder) is Rails' `?`.
        if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('?');
        } else {
            out.push(c);
        }
    }
    json!({ "__where_clause": out })
}

#[tokio::test]
async fn relation__where_chain__test_not_inverts_where_clause() {
    let cx = Cx::new(&[]).await;
    // `Post.where.not(title: "hello")`
    check(
        "L209",
        &clause(&WcPost::filter(WcPost::title.ne("hello")), &cx),
    );
}

#[tokio::test]
async fn relation__where_chain__test_not_eq_with_preceding_where() {
    let cx = Cx::new(&[]).await;
    // `Post.where(title: "hello").where.not(title: "world")`
    let q = WcPost::filter(WcPost::title.eq("hello")).filter(WcPost::title.ne("world"));
    check("L230", &clause(&q, &cx));
}

#[tokio::test]
async fn relation__where_chain__test_not_eq_with_succeeding_where() {
    let cx = Cx::new(&[]).await;
    // `Post.where.not(title: "hello").where(title: "world")`
    let q = WcPost::filter(WcPost::title.ne("hello")).filter(WcPost::title.eq("world"));
    check("L239", &clause(&q, &cx));
}

#[tokio::test]
async fn relation__where_chain__test_chaining_multiple() {
    let cx = Cx::new(&[]).await;
    // `Post.where.not(author_id: [1, 2]).where.not(title: "ruby on rails")`
    let q = WcPost::filter(WcPost::author_id.not_in_list([1_i64, 2]))
        .filter(WcPost::title.ne("ruby on rails"));
    check("L248", &clause(&q, &cx));
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_merging() {
    let cx = Cx::new(&[]).await;
    // `Developer.where(name: "Jamis").merge(Developer.unscope(:where))`: no condition; then `.where(name: "Jon")`.
    let merged =
        WcDev::filter(WcDev::name.eq("Jamis")).merge(WcDev::query().unscope(Clause::Where));
    check("L488", &clause(&merged, &cx));
    check("L489", &clause(&merged.filter(WcDev::name.eq("Jon")), &cx));
}

// ---- relation/where_clause_test.rb: `WhereClause#+`, `merge`, `empty?` on the `table` the Rails test builds ----

#[model(table = "table")]
pub struct WcTable {
    pub id: Id<WcTable>,
    pub name: String,
}

/// As [`clause`], with every value written in place (the rows where Rails inlined its literals).
fn inline_clause<M: loco_orm::__private::Model>(q: &Query<M>, cx: &Cx) -> Value {
    let sql = q.to_sql_inline(cx.db().dialect()).unwrap();
    let text = sql
        .split_once(" WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or_default();
    json!({ "__where_clause": text })
}

#[tokio::test]
async fn relation__where_clause__test_combines_two_where_clauses() {
    let cx = Cx::new(&[]).await;
    let q = WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Sean"));
    check("L14", &clause(&q, &cx));
}

#[tokio::test]
async fn relation__where_clause__test_an_empty_where_clause_is_the_identity_value_for() {
    let cx = Cx::new(&[]).await;
    let q = WcTable::filter(WcTable::id.eq(Id::new(1))).merge(WcTable::query());
    check("L29", &clause(&q, &cx));
}

#[tokio::test]
async fn relation__where_clause__test_merge_combines_two_where_clauses() {
    let cx = Cx::new(&[]).await;
    let a = WcTable::filter(WcTable::id.eq(Id::new(1)));
    let b = WcTable::filter(WcTable::name.eq("Sean"));
    check("L37", &inline_clause(&a.merge(b), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_merge_keeps_the_right_side_when_two_equality_clauses_reference_the_same_column(
) {
    let cx = Cx::new(&[]).await;
    let a = WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Sean"));
    let b = WcTable::filter(WcTable::name.eq("Jim"));
    check("L45", &inline_clause(&a.merge(b), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_merge_removes_bind_parameters_matching_overlapping_equality_clauses(
) {
    let cx = Cx::new(&[]).await;
    let a = WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Sean"));
    let b = WcTable::filter(WcTable::name.eq("Jim"));
    let (sql, binds) = a
        .merge(b.clone())
        .to_sql_with_binds(cx.db().dialect())
        .unwrap();
    // Two placeholders, and `Jim` (not `Sean`) is what is bound to the second.
    check(
        "L59",
        &clause(
            &WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Jim")),
            &cx,
        ),
    );
    assert_eq!(binds.len(), 2, "{sql}");
}

#[tokio::test]
async fn relation__where_clause__test_a_clause_knows_if_it_is_empty() {
    let cx = Cx::new(&[]).await;
    check("L105", &clause(&WcTable::query(), &cx));
    check(
        "L106",
        &clause(&WcTable::filter(loco_orm::raw::condition("anything")), &cx),
    );
}
