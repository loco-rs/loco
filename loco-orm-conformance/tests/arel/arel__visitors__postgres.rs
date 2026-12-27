//! `arel/visitors/postgres_test.rb`: nodes compiled by the PostgreSQL visitor.
//! Rails ran these on PostgreSQL only; on SQLite the trace has no SQL and the
//! oracle skips.

use loco_orm::model;
use loco_orm_conformance::arel::{name_does_not_match, name_matches, Product, User};
use loco_orm_conformance::prelude::*;

/// The class Arel's `Dot` visitor prints for the node, and whether the node is case sensitive: what
/// Rails reads from it. The operator PostgreSQL writes tells the case.
fn check_node(cond: &Cond<User>, class: Option<(&str, &str)>, case_sensitive: &str) {
    if let Some((key, class)) = class {
        let label = format!("1 [label=\"<f0>{class}\"]");
        check_held(key, &["assert_kind_of"], cond.to_dot().contains(&label));
    }
    let q = User::query().select(cond.clone());
    let sql = Sql::of(&q, loco_orm::Dialect::Postgres);
    let any_case = sql.only().contains(" ILIKE ") || sql.only().contains("~* ");
    check(case_sensitive, &!any_case);
}

/// The derived table `bar` of `Arel::Nodes::Lateral.new(subquery.as("bar"))`: its one column, `id`.
#[model(table_name = "bar", primary_key = none)]
pub struct Bar {
    pub id: Id<User>,
}

#[tokio::test]
async fn arel__visitors__postgres__test_locking_defaults_to_for_update() {
    let cx = Cx::arel().await;
    // On SQLite the clause renders as nothing, as in Rails, and the oracle checks that.
    let (rows, sql) = capture(User::query().lock().all().on(cx.db())).await;
    rows.expect("locked select");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_locking_allows_a_custom_string_to_be_used_as_a_lock() {
    let cx = Cx::arel().await;
    // Rails passes the string "FOR SHARE"; the typed builder spells it `for_share` and takes no text.
    let (rows, sql) = capture(User::query().for_share().all().on(cx.db())).await;
    rows.expect("locked select");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_should_know_how_to_visit_case_sensitive() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.like("foo%")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
    check_node(&User::name.like("foo%"), None, "L81");
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_should_know_how_to_visit_case_sensitive()
{
    let cx = Cx::arel().await;
    let q = User::filter(User::name.not_like("foo%")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
    check_node(&User::name.not_like("foo%"), None, "L115");
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_isnotdistinctfrom_should_construct_a_valid_generic_sql_statement(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from("Aaron Patterson"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_matches("foo%"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
    check_node(
        &User::name.ilike("foo%"),
        Some(("L72", "Arel::Nodes::Matches")),
        "L73",
    );
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_matches_can_handle_escape() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_matches(LikePattern::new("foo!%").escape('!')));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_does_not_match("foo%"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
    check_node(
        &User::name.not_ilike("foo%"),
        Some(("L106", "Arel::Nodes::DoesNotMatch")),
        "L107",
    );
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_doesnotmatch_can_handle_escape() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_does_not_match(LikePattern::new("foo!%").escape('!')));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

/// `users.id IN (SELECT id FROM users WHERE <cond>)`; Arel projects the bare name.
async fn id_in_users_where(cond: Cond<User>) {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.in_query(User::filter(cond).select(User::id))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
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
    let (rows, sql) = capture(q.all().on(cx.db())).await;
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
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_isnotdistinctfrom_should_handle_column_names_on_both_sides(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::first_name.is_not_distinct_from(User::last_name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_isnotdistinctfrom_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from(None::<String>));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

// ---- Regexp / NotRegexp (postgres_test.rb L138-L190) ---------------------------------------
//
// PostgreSQL renders `~`, `~*`, `!~`, `!~*`. Arel's SQLite visitor raises
// `NotImplementedError`; loco-orm reports `Error::Unsupported` before anything is sent, so
// there the statement list is empty and the oracle skips the SQL comparison.

/// Runs `q` and checks it against the trace at `L15`: sent on PostgreSQL,
/// `Unsupported` on SQLite.
async fn regexp_select(cx: &Cx, cond: Cond<User>) {
    let q = User::query().select(cond);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    regexp_outcome(cx, rows.map(|_| ()));
    check_sql("L15", &sql);
}

fn regexp_outcome(cx: &Cx, rows: loco_orm::Result<()>) {
    if cx.db().dialect() == loco_orm::error::Dialect::Sqlite {
        // `Error::Unsupported`, where Arel raises `NotImplementedError`.
        rows.expect_err("SQLite has no regexp operator");
    } else {
        rows.expect("query");
    }
}

/// `users.id IN (SELECT id FROM users WHERE <cond>)`.
async fn regexp_in_subquery(cond: Cond<User>) {
    let cx = Cx::arel().await;
    let node = User::id.in_query(User::filter(cond).select(User::id));
    let q = User::filter(node).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    regexp_outcome(&cx, rows.map(|_| ()));
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_isdistinctfrom_should_handle_column_names_on_both_sides(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::first_name.is_distinct_from(User::last_name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_isdistinctfrom_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_distinct_from(None::<String>));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_cube_should_know_how_to_visit_with_array_arguments() {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(cube((User::name, User::bool_)))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_cube_should_know_how_to_visit_with_cubedimension_argument(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(cube((User::name, User::bool_)))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_cube_should_know_how_to_generate_parenthesis_when_supplied_with_many_dimensions(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(cube((
            together((User::name,)),
            together((User::bool_, User::created_at)),
        )))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_visit_with_array_arguments(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(grouping_sets((User::name, User::bool_)))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_visit_with_cubedimension_argument(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(grouping_sets((User::name, User::bool_)))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_groupingset_should_know_how_to_generate_parenthesis_when_supplied_with_many_dimensions(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(grouping_sets((
            together((User::name,)),
            together((User::bool_, User::created_at)),
        )))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_rollup_should_know_how_to_visit_with_array_arguments()
{
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(rollup((User::name, User::bool_)))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_rollup_should_know_how_to_visit_with_cubedimension_argument(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(rollup((User::name, User::bool_)))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_rollup_should_know_how_to_generate_parenthesis_when_supplied_with_many_dimensions(
) {
    if rails_skipped() {
        return;
    }
    let q = User::query()
        .group(rollup((
            together((User::name,)),
            together((User::bool_, User::created_at)),
        )))
        .select(count_of(User::id));
    // PostgreSQL only: SQLite refuses the grouping element, as Arel raises there.
    let cx = Cx::arel().await;
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_regexp_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    regexp_select(&cx, User::name.regexp("foo.*")).await;
    check_node(
        &User::name.regexp("foo.*"),
        Some(("L140", "Arel::Nodes::Regexp")),
        "L141",
    );
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_regexp_can_handle_case_insensitive() {
    let cx = Cx::arel().await;
    regexp_select(&cx, User::name.regexp_ci("foo.*")).await;
    check_node(
        &User::name.regexp_ci("foo.*"),
        Some(("L149", "Arel::Nodes::Regexp")),
        "L150",
    );
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_regexp_can_handle_subqueries() {
    regexp_in_subquery(User::name.regexp("foo.*")).await;
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_notregexp_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    regexp_select(&cx, User::name.not_regexp("foo.*")).await;
    check_node(
        &User::name.not_regexp("foo.*"),
        Some(("L168", "Arel::Nodes::NotRegexp")),
        "L169",
    );
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_notregexp_can_handle_case_insensitive() {
    let cx = Cx::arel().await;
    regexp_select(&cx, User::name.not_regexp_ci("foo.*")).await;
    check_node(&User::name.not_regexp_ci("foo.*"), None, "L177");
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_notregexp_can_handle_subqueries() {
    regexp_in_subquery(User::name.not_regexp("foo.*")).await;
}

/// `Nodes::Lateral.new(subquery)`: `LATERAL (SELECT id FROM users WHERE users.name ILIKE 'foo%')`.
/// The typed join names the derived table, so the statement carries `AS "bar"` after the parens.
#[tokio::test]
async fn arel__visitors__postgres__test_encloses_lateral_queries_in_parens() {
    let _cx = Cx::arel().await;
    let sub = User::filter(User::name.ilike("foo%")).select(User::id);
    let q = User::query()
        .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(User::id))
        .select(User::id);
    // The test builds its own PostgreSQL visitor (no server needed): the statement is rendered for PostgreSQL on
    // every run and read at that visitor's recorded text.
    let sql = Sql::of(&q, loco_orm::Dialect::Postgres);
    check_sql_own("L15", &sql);
}

/// `Nodes::Lateral.new(subquery.as("bar"))`: `LATERAL (..) bar`.
#[tokio::test]
async fn arel__visitors__postgres__test_produces_lateral_queries_with_alias() {
    let _cx = Cx::arel().await;
    let sub = User::filter(User::name.ilike("foo%")).select(User::id);
    let q = User::query()
        .join_lateral::<Bar, _, _, _>(sub, Bar::id.eq(User::id))
        .select(User::id);
    // The test builds its own PostgreSQL visitor (no server needed): the statement is rendered for PostgreSQL on
    // every run and read at that visitor's recorded text.
    let sql = Sql::of(&q, loco_orm::Dialect::Postgres);
    check_sql_own("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_nodes_bindparam_increments_each_bind_param() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.eq("Aaron") & User::id.eq(Id::<User>::new(1))).select(User::id);
    let (rows, sql) = capture(q.clone().all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L15", &sql);
    // The numbers are what the test is about, and `check_sql` reads every placeholder alike.
    let numbered = Sql::of(&q, loco_orm::Dialect::Postgres);
    let (_, condition) = numbered.only().split_once(" WHERE ").expect("a condition");
    check("L196", &condition);
}

#[tokio::test]
async fn arel__visitors__postgres__test_should_support_distinct_on() {
    // Arel's SQLite visitor raises `NotImplementedError` for `DISTINCT ON`: the Rails test errors there.
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    // `SelectCore` with `DistinctOn.new(Arel.sql("aaron"))`: a statement of nothing else.
    let q = loco_orm::raw::select_text().distinct_on_sql("aaron");
    // SQLite has no `DISTINCT ON`: refused, as Arel raises `NotImplementedError`; nothing is sent.
    let sql = match loco_orm_conformance::sql::Renders::render(&q, cx.db().dialect()) {
        Ok((text, binds)) => loco_orm_conformance::sql::Sql {
            statements: vec![text],
            binds: vec![binds],
        },
        Err(loco_orm::Error::Unsupported { .. }) => loco_orm_conformance::sql::Sql {
            statements: Vec::new(),
            binds: Vec::new(),
        },
        Err(e) => panic!("{e}"),
    };
    check_sql("L15", &sql);
}

#[tokio::test]
async fn arel__visitors__postgres__test_should_support_distinct() {
    let cx = Cx::arel().await;
    // `SelectCore` with `Distinct.new`.
    let q = loco_orm::raw::select_text().distinct();
    check_sql(
        "L15",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}
