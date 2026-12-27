//! `arel/visitors/to_sql_test.rb` rows written against the recorded compiles (unit XB, sprint):
//! raw fragments (`raw_expr`), bare selects and unions of limited queries. The compiled node is read
//! inside the statement the query sends, as in the other rows of the file.
#![allow(non_snake_case)]

use loco_orm::expr::Alias;
use loco_orm::sql::{function, raw_expr, select, val};
use loco_orm_conformance::arel::{Product, User};
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_equality_should_handle_false() {
    let cx = Cx::arel().await;
    // `build_quoted(false, table[:active])` on both sides: `'f' = 'f'`.
    let q = User::query().select(val(false).eq(val(false)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

/// `users` read through its `active` column (the arel schema has it; `User` does not list it).
#[model(table_name = "users")]
pub struct UserActive {
    pub id: Id<UserActive>,
    pub active: Option<bool>,
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notequal_should_handle_false() {
    // Rails' recorded text quotes the value as `'f'`, which is not what a SQLite column of this type holds.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "arel-abstract-boolean",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    let q = UserActive::query().select(UserActive::active.ne(false));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_trueclass() {
    // Rails' recorded text quotes the value as `'t'`, which is not what a SQLite column of this type holds.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "arel-abstract-boolean",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    let q = User::query().select(User::bool_.eq(true));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_contain_a_single_space_before_order_by(
) {
    let cx = Cx::arel().await;
    // `table.order(table[:name])` with no projection: `SELECT FROM "users" ORDER BY "users"."name"`.
    let q = User::query().order(User::name).bare_select();
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L18", &sql);
    // `check_sql` reads any run of spaces as one; the test is about that one space.
    check_match("L296", sql.only(), "\"users\" ORDER BY");
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_arel_selectmanager_which_is_a_subquery(
) {
    let cx = Cx::arel().await;
    // `Table.new(:foo).project(:bar)` as a subquery: `(SELECT bar FROM "foo")`.
    let sub = User::query()
        .from_raw("\"foo\"")
        .select(raw_expr::<Id<User>>("bar"));
    let outer = User::filter(User::id.in_query(sub)).select(User::id);
    let sql = Sql::of(&outer, cx.db().dialect());
    let (_, subquery) = sql.only().split_once(" IN ").expect("a subquery");
    check("L373", &subquery);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwisexor(
) {
    // Rails writes `bitmap ^ 16`: a syntax error on SQLite, and 16th power on PostgreSQL.
    if known_gap(loco_orm_conformance::oracle::Dialect::Sqlite, "arel-caret")
        || known_gap(
            loco_orm_conformance::oracle::Dialect::Postgres,
            "arel-caret",
        )
    {
        return;
    }
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.bit_xor(16_i64));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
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

/// `table.where(table[:name].eq(n)).take(1)`: the number is written into the condition, as Rails does.
fn limited(n: i64) -> loco_orm::Query<User> {
    User::filter(loco_orm::raw::condition("\"users\".\"name\" = ?").bind(n))
        .limit(1)
        .bare_select()
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_encloses_select_statements_with_parentheses(
) {
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "arel-union-parentheses",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    // `left = table.where(name = 0).take(1)`, `right = ... = 1`, `Union.new(left, right)`.
    let q = limited(0).union(limited(1));
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unionall_encloses_select_statements_with_parentheses(
) {
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "arel-union-parentheses",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    let q = limited(0).union_all(limited(1));
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L18", &sql);
}

use loco_orm::raw::compound;

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_union_squashes_parenthesis_on_multiple_unions(
) {
    let _cx = Cx::arel().await;
    // `Union(Union(left, right), topright)` and `Union(topleft, Union(left, right))`.
    let nested = compound("left")
        .union(compound("right"))
        .union(compound("topright"));
    check("L653", &nested.to_sql());
    let right = compound("topleft").union(compound("left").union(compound("right")));
    check("L656", &right.to_sql());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unionall_squashes_parenthesis_on_multiple_union_alls(
) {
    let _cx = Cx::arel().await;
    let nested = compound("left")
        .union_all(compound("right"))
        .union_all(compound("topright"));
    check("L672", &nested.to_sql());
    let right = compound("topleft").union_all(compound("left").union_all(compound("right")));
    check("L675", &right.to_sql());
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
    let (rows, _sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check("L79", &retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_if_sql_literal_is_not_retryable(
) {
    let cx = Cx::arel().await;
    // `As.new(Arel.sql("`product.id`"), Arel.sql("`product.id`", retryable: true))`: the left side is not retryable.
    let q = User::query().select(raw_expr::<Id<User>>("1").as_(User::id));
    let (rows, _sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check("L109", &retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_bound_sql_literal(
) {
    let cx = Cx::arel().await;
    let q = User::filter(loco_orm::raw::condition("id IN (?)").bind_list([1_i64, 2, 3]))
        .select(User::id);
    let (rows, _sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check("L118", &retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_insert_statement_node(
) {
    let cx = Cx::arel().await;
    let (n, _sql) = capture(User::new().set(User::id, Id::new(1)).insert().on(cx.db())).await;
    n.expect("insert");
    check("L127", &retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_update_statement_node(
) {
    let cx = Cx::arel().await;
    let update = User::query()
        .all_rows()
        .change()
        .set(User::name, Some("x".to_string()));
    let (n, _sql) = capture(update.update_all().on(cx.db())).await;
    n.expect("update");
    check("L136", &retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_sql_literal(
) {
    let cx = Cx::arel().await;
    // `Arel.sql("COUNT(*)")`
    let q = User::query().select(raw_expr::<i64>("COUNT(*)"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L86", &sql);
    check("L88", &retryable_once());
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_not_change_retryable_if_sql_literal_is_marked_as_retryable(
) {
    let cx = Cx::arel().await;
    // `Arel.sql("COUNT(*)", retryable: true)`
    let count = loco_orm::raw::condition("COUNT(*)")
        .retryable()
        .expr::<i64>();
    let (rows, sql) = capture(User::query().select(count).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L95", &sql);
    let retryable = loco_orm_conformance::sql::captured_allow_retry() == [true];
    check_held("L97", &["assert"], retryable);
    check_held("L97", &["assert"], retryable);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_mark_collector_as_non_retryable_when_visiting_delete_statement_node(
) {
    let cx = Cx::arel().await;
    let (n, sql) = capture(User::query().all_rows().delete_all().on(cx.db())).await;
    n.expect("delete");
    check_sql("L143", &sql);
    check("L145", &retryable_once());
}
