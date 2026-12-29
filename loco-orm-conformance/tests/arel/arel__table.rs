//! `arel/table_test.rb`. Most rows project nothing (`SELECT FROM`): na(R12), D66.

use loco_orm::query::TableAlias as _;
use loco_orm_conformance::arel::{User, Users2};
use loco_orm_conformance::oracle::check_node_sql;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::SqlText;

use super::arel__select_manager::check_join;
use super::xc_nodes2::written;

#[tokio::test]
async fn arel__table__test_take_should_add_a_limit() {
    let cx = Cx::arel().await;
    // `SELECT *` (D74 `star-vs-columns`); the limit is bound.
    let (rows, sql) = capture(User::query().limit(1).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L148", &sql);
}

#[tokio::test]
async fn arel__table__test_skip_should_add_an_offset() {
    let cx = Cx::arel().await;
    // Rails projects nothing and `OFFSET 2` stands alone.
    let q = User::query().offset(2).bare_select();
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L42", &sql);
}

#[tokio::test]
async fn arel__table__test_having_adds_a_having_clause() {
    let cx = Cx::arel().await;
    let q = User::query()
        .having(User::id.eq(Id::<User>::new(10)))
        .bare_select();
    // Rails only compiles this; SQLite refuses a bare HAVING at run time, so only the SQL is judged.
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L49", &sql);
}

#[tokio::test]
async fn arel__table__test_backwards_compat_join_takes_a_second_argument_for_join_type() {
    let cx = Cx::arel().await;
    let q = User::query()
        .left_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .bare_select();
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L74", &sql);
}

#[tokio::test]
async fn arel__table__test_backwards_compat_join_creates_an_outer_join() {
    let cx = Cx::arel().await;
    let q = User::query()
        .left_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .bare_select();
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L88", &sql);
}

#[tokio::test]
async fn arel__table__test_group_should_create_a_group() {
    let cx = Cx::arel().await;
    let q = User::query().group(User::id).records().bare_select();
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L100", &sql);
}

#[tokio::test]
async fn arel__table__test_where_returns_a_tree_manager() {
    let cx = Cx::arel().await;
    let q = User::query()
        .filter(User::id.eq(Id::<User>::new(1)))
        .select(User::id);
    let (rows, sql) = capture(q.clone().all().on(cx.db())).await;
    rows.expect("query");
    let manager = written(&cx, async { q.all().on(cx.db()).await }).await;
    check_node_sql("L168", &manager);
    check_sql("L169", &sql);
}

// ---- SQL-literal arguments (unit XP, D3513): compiled, not run (`foo` names nothing). ----

fn compiled(
    cx: &Cx,
    q: &impl loco_orm_conformance::sql::Renders,
) -> loco_orm_conformance::sql::Sql {
    loco_orm_conformance::sql::Sql::of(q, cx.db().dialect())
}

#[tokio::test]
async fn arel__table__test_order_should_take_an_order() {
    let cx = Cx::arel().await;
    // `@relation.order "foo"`.
    let q = User::query()
        .order(loco_orm::sql::raw_expr::<i64>("foo"))
        .bare_select();
    check_sql("L140", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__table__test_project_can_project() {
    let cx = Cx::arel().await;
    // `@relation.project SqlLiteral.new "*"`
    let q = User::query().select(loco_orm::sql::raw_expr::<i64>("*"));
    check_sql("L155", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__table__test_project_takes_multiple_parameters() {
    let cx = Cx::arel().await;
    // `@relation.project SqlLiteral.new("*"), SqlLiteral.new("*")`
    let q = User::query().select((
        loco_orm::sql::raw_expr::<i64>("*"),
        loco_orm::sql::raw_expr::<i64>("*"),
    ));
    check_sql("L160", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__table__test_backwards_compat_join_raises_emptyjoinerror_on_empty() {
    let _cx = Cx::arel().await;
    // `@relation.join ""`
    let r = User::query().joins_text("").map(|_| ());
    check_raises("L64", &r);
}

#[tokio::test]
async fn arel__table__test_new_should_accept_literal_sql() {
    let _cx = Cx::arel().await;
    // `Table.new Arel.sql("generate_series(4, 2)")`; `rel.name` is the literal.
    let rel = User::query().from_raw("generate_series(4, 2)");
    check("L127", &rel.source_text().map(str::to_owned));
}

#[tokio::test]
async fn arel__table__test_should_have_a_name() {
    let _cx = Cx::arel().await;
    // `@relation.name`
    check("L178", &<User as loco_orm::Model>::TABLE.to_owned());
}

#[tokio::test]
async fn arel__table__test_when_given_a_symbol_manufactures_an_attribute_if_the_symbol_names_an_attribute_within_the_relation(
) {
    let _cx = Cx::arel().await;
    // `@relation[:id].name`
    fn column_name<C: loco_orm::Column>(_: C) -> &'static str {
        C::NAME
    }
    check("L185", &column_name(User::id).to_owned());
}

loco_orm::alias!(
    /// `Table.new :users, as: "foo"`.
    UsersFoo = User as "foo"
);
loco_orm::alias!(
    /// `Table.new :users, as: "users"`.
    UsersUsers = User as "users"
);

/// The table a query reads, as its `FROM` names it.
fn from_of(cx: &Cx, q: &impl loco_orm_conformance::sql::Renders) -> Sql {
    let sql = compiled(cx, q);
    let (_, from) = sql.statements[0].split_once(" FROM ").unwrap();
    Sql::of(
        &loco_orm_conformance::sql::SqlText(from.to_owned()),
        cx.db().dialect(),
    )
}

#[tokio::test]
async fn arel__table__test_new_should_accept_a_hash() {
    let cx = Cx::arel().await;
    // `Table.new :users, as: "foo"`: `table_alias` is `foo`
    let q = User::query().from_alias::<UsersFoo>();
    let from = from_of(&cx, &q);
    if cx.db().dialect() == loco_orm::Dialect::Sqlite {
        // Rails leaves the optional `AS` out here and writes it for `@relation.alias` (L110).
        if from.statements != [r#""users" AS "foo""#] {
            panic!("the table has no alias: {:?}", from.statements);
        }
    } else {
        check_subject_sql(1, &from);
    }
    check("L117", &UsersFoo::NAME.to_owned());
}

#[tokio::test]
async fn arel__table__test_new_ignores_as_if_it_equals_name() {
    let cx = Cx::arel().await;
    // `Table.new :users, as: "users"`: an alias equal to the name is no alias
    let q = User::query().from_alias::<UsersUsers>();
    let from = from_of(&cx, &q);
    check_subject_sql(1, &from);
    // `table_alias`: what follows the table's own name.
    let alias = from.statements[0].strip_prefix("\"users\"").unwrap();
    check("L122", &(!alias.is_empty()).then(|| alias.to_owned()));
}

#[tokio::test]
async fn arel__table__test_new_should_accept_arel_nodes() {
    let cx = Cx::arel().await;
    // `Table.new NamedFunction.new("generate_series", [4, 2])`
    let series = loco_orm::sql::select(loco_orm::sql::function(
        "generate_series",
        [
            loco_orm::sql::raw_expr::<i64>("4"),
            loco_orm::sql::raw_expr::<i64>("2"),
        ],
    ));
    check_subject_sql(1, &Sql::of(&series, cx.db().dialect()));
    // A source is text, so the table is the function's text; `rel.name` is what the query reads from.
    let text = series.to_sql_inline(cx.db().dialect()).unwrap();
    let rel = User::query().from_text(text.trim_start_matches("SELECT "));
    let name = rel.source_text().map(|t| SqlText(t.to_owned()));
    check_node_sql("L133", &Sql::of(&name.unwrap(), cx.db().dialect()));
}

#[tokio::test]
async fn arel__table__test_alias_should_create_a_node_that_proxies_to_a_table() {
    let cx = Cx::arel().await;
    // `@relation.alias`: the alias is `users_2`, its `id` is `"users_2"."id"`
    let joined = User::query()
        .join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(Users2::col(User::id));
    let joined = compiled(&cx, &joined);
    let (id, _) = joined.statements[0].split_once(" FROM ").unwrap();
    let id = id.strip_prefix("SELECT ").unwrap().to_owned();
    check_subject_sql(
        1,
        &Sql::of(&loco_orm_conformance::sql::SqlText(id), cx.db().dialect()),
    );
    check("L109", &Users2::NAME.to_owned());
    // `node[:id].relation` is the aliased table.
    let q = User::query().from_alias::<Users2>();
    check_node_sql("L110", &from_of(&cx, &q));
}

#[tokio::test]
async fn arel__table__test_should_create_join_nodes() {
    let cx = Cx::arel().await;
    // `@relation.create_join "foo", "bar"`
    let q = User::query().join_as::<Users2, _, _>(loco_orm::raw::condition("bar").into());
    check_join(
        &cx,
        &compiled(&cx, &q),
        "INNER JOIN",
        ["L13", "L14", "L15"],
    );
}

#[tokio::test]
async fn arel__table__test_should_create_join_nodes_with_a_klass() {
    let cx = Cx::arel().await;
    // `@relation.create_join "foo", "bar", Arel::Nodes::FullOuterJoin`
    let q = User::query().full_join_as::<Users2, _, _>(loco_orm::raw::condition("bar").into());
    check_join(
        &cx,
        &compiled(&cx, &q),
        "FULL OUTER JOIN",
        ["L20", "L21", "L22"],
    );
}

#[tokio::test]
async fn arel__table__test_should_create_join_nodes_with_a_klass_2() {
    let cx = Cx::arel().await;
    // `@relation.create_join "foo", "bar", Arel::Nodes::OuterJoin`
    let q = User::query().left_join_as::<Users2, _, _>(loco_orm::raw::condition("bar").into());
    check_join(
        &cx,
        &compiled(&cx, &q),
        "LEFT OUTER JOIN",
        ["L27", "L28", "L29"],
    );
}

#[tokio::test]
async fn arel__table__test_should_create_join_nodes_with_a_klass_3() {
    let cx = Cx::arel().await;
    // `@relation.create_join "foo", "bar", Arel::Nodes::RightOuterJoin`
    let q = User::query().right_join_as::<Users2, _, _>(loco_orm::raw::condition("bar").into());
    check_join(
        &cx,
        &compiled(&cx, &q),
        "RIGHT OUTER JOIN",
        ["L34", "L35", "L36"],
    );
}
