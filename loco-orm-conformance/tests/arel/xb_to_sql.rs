//! `arel/visitors/to_sql_test.rb` rows written against the recorded compiles (unit XB, sprint):
//! raw fragments (`raw_expr`), bare selects and unions of limited queries. The compiled node is read
//! inside the statement the query sends, as in the other rows of the file.
#![allow(non_snake_case)]

use loco_orm::expr::Alias;
use loco_orm::sql::{function, raw_expr, select, val};
use loco_orm_conformance::arel::{Product, User};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_equality_should_handle_false() {
    let cx = Cx::arel().await;
    // `build_quoted(false, table[:active])` on both sides: `'f' = 'f'`.
    let q = User::query().select(val(false).eq(val(false)));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

/// `users` read through its `active` column (the arel schema has it; `User` does not list it).
#[model(table = "users")]
pub struct UserActive {
    pub id: Id<UserActive>,
    pub active: Option<bool>,
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notequal_should_handle_false() {
    let cx = Cx::arel().await;
    let q = UserActive::query().select(UserActive::active.ne(false));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_trueclass() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::bool_.eq(true));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_contain_a_single_space_before_order_by(
) {
    let cx = Cx::arel().await;
    // `table.order(table[:name])` with no projection: `SELECT FROM "users" ORDER BY "users"."name"`.
    let q = User::query().order_by(User::name).bare_select();
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_arel_selectmanager_which_is_a_subquery(
) {
    let cx = Cx::arel().await;
    // `Table.new(:foo).project(:bar)` as a subquery: `(SELECT bar FROM "foo")`.
    let sub = User::query()
        .from_raw("\"foo\"")
        .select(raw_expr::<Id<User>>("bar"));
    let q = User::filter(User::id.in_query(sub)).select(User::id);
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwisexor(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.bit_xor(16_i64));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_table_should_compile_nodes_with_bind_params(
) {
    let cx = Cx::arel().await;
    // `NamedFunction.new("generate_series", [4, bp])`: `generate_series(4, ?)` (written, not run: SQLite has no such function).
    let q = select(function::<i64>(
        "generate_series",
        [val(4_i64).nullable(), val(1_i64).nullable()],
    ));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

fn limited(name: &str) -> loco_orm::Select<User, Id<User>> {
    User::filter(User::name.eq(name)).limit(1).select(User::id)
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_encloses_select_statements_with_parentheses(
) {
    let cx = Cx::arel().await;
    // `left = table.where(name = 0).take(1)`, `right = ... = 1`, `Union.new(left, right)`.
    let q = limited("0").union(limited("1"));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unionall_encloses_select_statements_with_parentheses(
) {
    let cx = Cx::arel().await;
    let q = limited("0").union_all(limited("1"));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
}

fn raw(text: &str) -> loco_orm::Select<(), Option<String>> {
    select(raw_expr::<String>(text))
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_squashes_parenthesis_on_multiple_unions(
) {
    let cx = Cx::arel().await;
    // `Union(Union(left, right), topright)` and `Union(topleft, Union(left, right))`.
    let q = raw("left").union(raw("right")).union(raw("topright"));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
    let q = raw("topleft").union(raw("left").union(raw("right")));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unionall_squashes_parenthesis_on_multiple_union_alls(
) {
    let cx = Cx::arel().await;
    let q = raw("left")
        .union_all(raw("right"))
        .union_all(raw("topright"));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
    let q = raw("topleft").union_all(raw("left").union_all(raw("right")));
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L18", &sql);
}

// ---- `collector.retryable`: whether a connection error may be retried for the statement that is sent
// (`StatementEvent::allow_retry`, Rails `payload[:allow_retry]`). Rails' collector flag is false for each. ----

/// Whether the one statement `sql` captured could be retried after a connection error.
fn retryable_once() -> bool {
    let flags = loco_orm_conformance::sql::captured_allow_retry();
    // One statement was sent; any other count reads as retryable, so the check fails.
    flags.len() != 1 || flags[0]
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_named_function(
) {
    let cx = Cx::arel().await;
    // `NamedFunction.new("ABS", [@table])`: a function that is not an aggregate.
    let q = User::query().select(function::<i64>("ABS", [raw_expr::<i64>("1")]));
    let (rows, _sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    loco_orm_conformance::oracle::check_held("L79", &["assert_equal"], !retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_if_sql_literal_is_not_retryable(
) {
    let cx = Cx::arel().await;
    // `As.new(Arel.sql("`product.id`"), Arel.sql("`product.id`", retryable: true))`: the left side is not retryable.
    let q = User::query().select(raw_expr::<Id<User>>("1").as_(User::id));
    let (rows, _sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    loco_orm_conformance::oracle::check_held("L109", &["assert_equal"], !retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_bound_sql_literal(
) {
    let cx = Cx::arel().await;
    let q = User::filter(loco_orm::raw::condition("id IN (?)").bind_list([1_i64, 2, 3]))
        .select(User::id);
    let (rows, _sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    loco_orm_conformance::oracle::check_held("L118", &["assert_equal"], !retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_insert_statement_node(
) {
    let cx = Cx::arel().await;
    let (n, _sql) = capture(User::new().id(Id::new(1)).insert(cx.db())).await;
    n.expect("insert");
    loco_orm_conformance::oracle::check_held("L127", &["assert_equal"], !retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_update_statement_node(
) {
    let cx = Cx::arel().await;
    let update = User::query()
        .all_rows()
        .change()
        .name(Some("x".to_string()));
    let (n, _sql) = capture(update.update_all(cx.db())).await;
    n.expect("update");
    loco_orm_conformance::oracle::check_held("L136", &["assert_equal"], !retryable_once());
}
