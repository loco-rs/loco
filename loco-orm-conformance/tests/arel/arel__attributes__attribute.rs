//! `arel/attributes/attribute_test.rb`. Arel builds `Table.new(:users)` queries and
//! compares `to_sql`; a port runs the same query on the `FakeRecord` tables and
//! compares the captured statement.

use loco_orm_conformance::arel::{name_does_not_match, name_matches, Product, User};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.is_not_null()).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L27", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.is_null()).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L412", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_maximum_should_generate_proper_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(max(User::id)).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L337", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_minimum_should_generate_proper_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(min(User::id)).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L353", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_asc_should_generate_asc_in_sql() {
    let cx = Cx::arel().await;
    let q = User::query().order(User::id.asc()).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1063", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.gt(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    // Rails inlines `10`; loco-orm binds it (sql-equivalences.toml: bind-vs-literal).
    check_sql("L75", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_desc_should_generate_desc_in_sql() {
    let cx = Cx::arel().await;
    let q = User::query().order(User::id.desc()).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1079", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_should_generate_in_in_sql() {
    let cx = Cx::arel().await;
    let ids = [1, 2, 3].map(Id::<User>::new);
    let q = User::filter(User::id.in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L762", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let any = Cond::any_of([1, 2].map(|n| User::id.le(Id::<User>::new(n))));
    let (rows, sql) = capture(User::filter(any).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    // Rails wraps the ORs in parentheses and inlines the bounds.
    check_sql("L290", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let all = User::id.le(Id::<User>::new(1)) & User::id.le(Id::<User>::new(2));
    let (rows, sql) = capture(User::filter(all).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L306", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_can_be_constructed_with_a_union() {
    let cx = Cx::arel().await;
    let union = User::query()
        .select(User::id)
        .union(User::query().select(User::id));
    let q = User::filter(User::id.in_query(union)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    // Rails records only the predicate, with the union in doubled parentheses.
    check_sql("L965", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let by_name = User::filter(User::name.gt("fake_name")).select(User::id);
    let (rows, sql) = capture(by_name.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L95", &sql);
    // L99 is not ported: Rails compares the DATE column `created_at` with
    // `Time.now` at recording time ('2026-12-02 17:01:52 +0000', inlined as Arel's
    // fake quoting leaves it). A typed `Date` column takes no instant, and the date
    // alone is a different bound; the bind-aware check (D73) caught the old port,
    // which bound midnight and passed.
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [1, 2].map(|n| User::id.gt(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L113", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [1, 2].map(|n| User::id.gt(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L129", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.ge(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L145", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.ge("fake_name")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L154", &sql);
    // The `created_at` assertion (`Time.now`, inlined at recording time) is not ported;
    // see `test_gt_should_accept_various_data_types`.
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [1, 2].map(|n| User::id.ge(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L172", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [1, 2].map(|n| User::id.ge(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L188", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.lt(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L204", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.lt("fake_name")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L213", &sql);
    // The `created_at` assertion (`Time.now`, inlined at recording time) is not ported;
    // see `test_gt_should_accept_various_data_types`.
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [1, 2].map(|n| User::id.lt(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L231", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [1, 2].map(|n| User::id.lt(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L247", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.le(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L263", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.le("fake_name")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L272", &sql);
    // The `created_at` assertion (`Time.now`, inlined at recording time) is not ported;
    // see `test_gt_should_accept_various_data_types`.
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L403", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [1, 2].map(|n| User::id.eq(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L428", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [1, 2].map(|n| User::id.eq(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L452", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [[1, 2], [3, 4]].map(|ids| User::id.in_list(ids.map(Id::<User>::new))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L778", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [[1, 2], [3, 4]].map(|ids| User::id.in_list(ids.map(Id::<User>::new))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L794", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_should_generate_not_in_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.not_in_list([1, 2, 3].map(Id::<User>::new))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L999", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [[1, 2], [3, 4]].map(|ids| User::id.not_in_list(ids.map(Id::<User>::new))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1015", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [[1, 2], [3, 4]].map(|ids| User::id.not_in_list(ids.map(Id::<User>::new))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1031", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_all_should_generate_ands_in_sql_2() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [1, 2].map(|n| User::id.eq(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1047", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_equality_to_sql_should_produce_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(1))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1118", &sql);
}

// `!=` rows (D74 `not-equal-spelling`): loco-orm writes `<>`.

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.ne(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        [1, 2].map(|n| User::id.ne(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L43", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        [1, 2].map(|n| User::id.ne(Id::<User>::new(n))),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L59", &sql);
}

// `matches` rows. Arel's `matches` is `ILIKE` on PostgreSQL and `LIKE` on SQLite;
// loco-orm's `ilike` is the case-insensitive match on both.

#[tokio::test]
async fn arel__attributes__attribute__test_matches_should_generate_like_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(name_matches("%bacon%")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L476", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(["%chunky%", "%bacon%"].map(name_matches))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L492", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(["%chunky%", "%bacon%"].map(name_matches))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L508", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_should_generate_not_like_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(name_does_not_match("%bacon%")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L524", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(
        ["%chunky%", "%bacon%"].map(name_does_not_match),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L540", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(
        ["%chunky%", "%bacon%"].map(name_does_not_match),
    ))
    .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L556", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_average_should_generate_the_proper_sql() {
    let cx = Cx::arel().await;
    let q = User::query().select(avg(User::id.raw()));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L321", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_sum_should_generate_the_proper_sql() {
    let cx = Cx::arel().await;
    let q = User::query().select(sum(User::id.raw()));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L369", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_handle_comparing_with_a_subquery() {
    let cx = Cx::arel().await;
    // `karma` is an integer and `AVG` a double: a comparison widens (D81), `set` does not.
    let average = User::query().select(avg(User::karma));
    let q = User::filter(User::karma.gt(average.scalar()));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L86", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_contains_should_generate_in_sql() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    let q = Product::filter(Product::tags.contains(["foo", "bar"])).select(Product::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1095", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_overlaps_should_generate_in_sql() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::arel().await;
    let q = Product::filter(Product::tags.overlaps(["foo", "bar"])).select(Product::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1109", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_type_casting_does_not_type_cast_sqlliteral_nodes() {
    let cx = Cx::arel().await;
    // `table["id"].eq(Arel.sql("(select 1)"))`: a raw expression is written as it is, never cast
    // to the column's type (unit XP, D3513). Compiled, not run.
    use loco_orm_conformance::arel::{Bar, Foo};
    let q =
        Foo::filter(Foo::id.eq(loco_orm::sql::raw_expr::<Id<Bar>>("(select 1)"))).select(Foo::id);
    check_sql(
        "L1157",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

// ---- node-class rows (unit XP, D3523): `assert_kind_of Nodes::X` is the operator the statement carries ----
use loco_orm::sql::{avg, count_of, max, min, sum};

/// The `WHERE` text of a condition over `users` (compiled, not run): what `Table.new(:users)[:id].<predicate>` becomes.
fn where_text(cx: &Cx, cond: loco_orm::Cond<User>) -> String {
    let (sql, _) = User::filter(cond)
        .select(User::id)
        .to_sql_with_binds(cx.db().dialect())
        .unwrap();
    sql.split_once(" WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or_default()
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_should_create_a_notequal_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L11",
        &Sql::of(
            &User::filter(User::id.ne(Id::new(10))).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_create_a_greaterthan_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L68",
        &Sql::of(
            &User::filter(User::id.gt(Id::new(10))).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_should_create_a_greaterthanorequal_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L138",
        &Sql::of(
            &User::filter(User::id.ge(Id::new(10))).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_should_create_a_lessthan_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L197",
        &Sql::of(
            &User::filter(User::id.lt(Id::new(10))).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_should_create_a_lessthanorequal_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L256",
        &Sql::of(
            &User::filter(User::id.le(Id::new(10))).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L36",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                User::id.ne(Id::new(1)),
                User::id.ne(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L52",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                User::id.ne(Id::new(1)),
                User::id.ne(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L106",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                User::id.gt(Id::new(1)),
                User::id.gt(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L122",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                User::id.gt(Id::new(1)),
                User::id.gt(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L165",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                User::id.ge(Id::new(1)),
                User::id.ge(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L181",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                User::id.ge(Id::new(1)),
                User::id.ge(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L224",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                User::id.lt(Id::new(1)),
                User::id.lt(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L240",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                User::id.lt(Id::new(1)),
                User::id.lt(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L283",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                User::id.le(Id::new(1)),
                User::id.le(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L299",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                User::id.le(Id::new(1)),
                User::id.le(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L421",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                User::id.eq(Id::new(1)),
                User::id.eq(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L445",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                User::id.eq(Id::new(1)),
                User::id.eq(Id::new(2)),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_average_should_create_a_avg_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L315",
        &Sql::of(
            &User::query().select(avg(User::id.raw())),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_maximum_should_create_a_max_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L331",
        &Sql::of(&User::query().select(max(User::id)), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_minimum_should_create_a_min_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L347",
        &Sql::of(&User::query().select(min(User::id)), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_sum_should_create_a_sum_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L363",
        &Sql::of(
            &User::query().select(sum(User::id.raw())),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_count_should_return_a_count_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L379",
        &Sql::of(&User::query().select(count_of(User::id)), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_should_create_a_matches_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L469",
        &Sql::of(
            &User::filter(name_matches("%bacon%")).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L485",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                name_matches("%chunky%"),
                name_matches("%bacon%"),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L501",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                name_matches("%chunky%"),
                name_matches("%bacon%"),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_should_create_a_doesnotmatch_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L517",
        &Sql::of(
            &User::filter(name_does_not_match("%bacon%")).select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L533",
        &Sql::of(
            &User::filter(loco_orm::Cond::any_of([
                name_does_not_match("%chunky%"),
                name_does_not_match("%bacon%"),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    check_node_sql(
        "L549",
        &Sql::of(
            &User::filter(loco_orm::Cond::all_of([
                name_does_not_match("%chunky%"),
                name_does_not_match("%bacon%"),
            ]))
            .select(User::id),
            cx.db().dialect(),
        ),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_standard_range() {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(1)..=Id::new(3));
    check_node_sql(
        "L567",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(..=Id::new(3));
    check_node_sql(
        "L580",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_quoted_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(..=Id::new(3));
    check_node_sql(
        "L590",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_an_exclusive_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(..Id::new(3));
    check_node_sql(
        "L600",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_quoted_exclusive_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(..Id::new(3));
    check_node_sql(
        "L610",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_an_infinite_range() {
    let cx = Cx::arel().await;
    let cond = User::id.in_range::<_, Id<User>>(..);
    check_node_sql(
        "L620",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_quoted_infinite_range()
{
    let cx = Cx::arel().await;
    let cond = User::id.in_range::<_, Id<User>>(..);
    check_node_sql(
        "L627",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_range_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(0)..);
    check_node_sql(
        "L634",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_range_implicitly_starting_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(..=Id::new(0));
    check_node_sql(
        "L644",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_range_implicitly_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(0)..);
    check_node_sql(
        "L654",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_an_exclusive_range_implicitly_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(0)..);
    check_node_sql(
        "L664",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_quoted_range_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(0)..);
    check_node_sql(
        "L674",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_an_exclusive_range() {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(0)..Id::new(3));
    check_node_sql(
        "L698",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_range_where_the_begin_and_end_are_equal(
) {
    let cx = Cx::arel().await;
    let cond = User::id.in_range(Id::new(1)..=Id::new(1));
    check_node_sql(
        "L714",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_standard_range() {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(Id::new(1)..=Id::new(3));
    check_node_sql(
        "L805",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(..=Id::new(3));
    check_node_sql(
        "L823",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_quoted_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(..=Id::new(3));
    check_node_sql(
        "L833",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_an_exclusive_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(..Id::new(3));
    check_node_sql(
        "L843",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_quoted_exclusive_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(..Id::new(3));
    check_node_sql(
        "L853",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_an_infinite_range() {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range::<_, Id<User>>(..);
    check_node_sql(
        "L863",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_quoted_infinite_range(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range::<_, Id<User>>(..);
    check_node_sql(
        "L870",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_range_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(Id::new(0)..);
    check_node_sql(
        "L877",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_range_implicitly_starting_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(..=Id::new(0));
    check_node_sql(
        "L887",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_range_implicitly_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(Id::new(0)..);
    check_node_sql(
        "L897",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_quoted_range_ending_at_infinity(
) {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(Id::new(0)..);
    check_node_sql(
        "L907",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_an_exclusive_range()
{
    let cx = Cx::arel().await;
    let cond = User::id.not_in_range(Id::new(0)..Id::new(3));
    check_node_sql(
        "L931",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_can_be_constructed_with_a_list() {
    let cx = Cx::arel().await;
    let cond = User::id.in_list([Id::new(1), Id::new(2), Id::new(3)]);
    check_node_sql(
        "L737",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_can_be_constructed_with_a_list() {
    let cx = Cx::arel().await;
    let cond = User::id.not_in_list([Id::new(1), Id::new(2), Id::new(3)]);
    check_node_sql(
        "L974",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_all_should_create_a_grouping_node_2() {
    let cx = Cx::arel().await;
    let cond = loco_orm::Cond::all_of([User::id.eq(Id::new(1)), User::id.eq(Id::new(2))]);
    check_node_sql(
        "L1040",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_asc_should_create_an_ascending_node() {
    let cx = Cx::arel().await;
    let q = User::query().order(User::id.asc()).select(User::id);
    check_node_sql("L1056", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_desc_should_create_a_descending_node() {
    let cx = Cx::arel().await;
    let q = User::query().order(User::id.desc()).select(User::id);
    check_node_sql("L1072", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_can_be_constructed_with_a_subquery() {
    let cx = Cx::arel().await;
    // `attribute.in(mgr)` with `mgr` selecting users.id where name does_not_match_all
    let sub = User::filter(loco_orm::Cond::all_of([
        name_does_not_match("%chunky%"),
        name_does_not_match("%bacon%"),
    ]))
    .select(User::id);
    let q = User::filter(User::id.in_query(sub)).select(User::id);
    check_node_sql("L730", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_can_be_constructed_with_a_subquery() {
    let cx = Cx::arel().await;
    // `attribute.not_in(mgr)`
    let sub = User::filter(loco_orm::Cond::all_of([
        name_does_not_match("%chunky%"),
        name_does_not_match("%bacon%"),
    ]))
    .select(User::id);
    let q = User::filter(User::id.not_in_query(sub)).select(User::id);
    check_node_sql("L955", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    let cond = loco_orm::Cond::any_of([
        User::id.in_values([Id::new(1)]),
        User::id.in_values([Id::new(2)]),
    ]);
    check_node_sql(
        "L771",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    let cond = loco_orm::Cond::all_of([
        User::id.in_values([Id::new(1)]),
        User::id.in_values([Id::new(2)]),
    ]);
    check_node_sql(
        "L787",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_any_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    let cond = loco_orm::Cond::any_of([
        User::id.not_in_values([Id::new(1)]),
        User::id.not_in_values([Id::new(2)]),
    ]);
    check_node_sql(
        "L1008",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_all_should_create_a_grouping_node() {
    let cx = Cx::arel().await;
    let cond = loco_orm::Cond::all_of([
        User::id.not_in_values([Id::new(1)]),
        User::id.not_in_values([Id::new(2)]),
    ]);
    check_node_sql(
        "L1024",
        &Sql::of(&User::filter(cond).select(User::id), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__attributes__attribute__test_count_should_take_a_distinct_param() {
    let cx = Cx::arel().await;
    // `relation[:id].count(nil)`: a plain count, no `distinct`
    let q = User::query().select(count_of(User::id));
    let sql = Sql::of(&q, cx.db().dialect());
    check_node_sql("L385", &sql);
    let distinct = sql.statements[0].contains("COUNT(DISTINCT").then_some(true);
    check("L386", &distinct);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_should_return_an_equality_node() {
    let cx = Cx::arel().await;
    // `attribute.eq 1`: the left side is the attribute, the right side is 1, the node is an equality
    let q = User::filter(User::id.eq(Id::new(1))).select(User::id);
    let sql = Sql::of(&q, cx.db().dialect());
    check_node_sql(
        "L394",
        &Sql::of(&User::query().select(User::id), cx.db().dialect()),
    );
    let right = match &sql.binds_of(0)[0] {
        loco_orm::Value::I64(n) => *n,
        other => panic!("oracle: the bound value is {other:?}"),
    };
    check("L395", &right);
    check_node_sql("L396", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_contains_should_create_a_contains_node() {
    let cx = Cx::arel().await;
    // `relation[:tags].contains(["foo", "bar"])`: Arel writes the array uncast, as the quoted text of the Ruby
    // array, between the attribute and `@>`.
    let q = Product::filter(array_operator("@>", &["foo", "bar"])).select(Product::id);
    check_node_sql("L1088", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_overlaps_should_create_an_overlaps_node() {
    let cx = Cx::arel().await;
    // `relation[:tags].overlaps(["foo", "bar"])`
    let q = Product::filter(array_operator("&&", &["foo", "bar"])).select(Product::id);
    check_node_sql("L1102", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_type_casting_type_casts_when_given_an_explicit_caster() {
    let cx = Cx::arel().await;
    // `Table.new(:foo, type_caster: caster)`: `id` is an integer column and takes `1` for "1"; `other_id` stays text
    let q = Foo::filter(loco_orm::Cond::all_of([
        Foo::id.eq(Id::new(1)),
        Foo::other_id.eq("2"),
    ]))
    .select(Foo::id);
    let sql = Sql::of(&q, cx.db().dialect());
    check_held("L1144", &["assert"], sql.binds_of(0).len() == 2);
    check_held(
        "L1144",
        &["assert"],
        sql.statements[0].contains("\"foo\".\"id\" = "),
    );
    let inline = q.to_sql_inline(cx.db().dialect()).unwrap();
    let condition = inline.split_once(" WHERE ").unwrap().1.to_owned();
    check("L1145", &condition);
}

/// `Table.new(:foo)` of the type-casting rows: an integer `id` and a text `other_id`.
#[model(table_name = "foo")]
pub struct Foo {
    pub id: Id<Foo>,
    pub other_id: String,
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_an_endless_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    // `attribute.between(Float::INFINITY..)`: a range that starts at +Infinity holds no value
    let q = FloatUser::filter(FloatUser::score.in_range(f64::INFINITY..)).select(FloatUser::id);
    check_node_sql("L684", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_between_can_be_constructed_with_a_beginless_range_ending_in_infinity(
) {
    let cx = Cx::arel().await;
    // `attribute.between(..-Float::INFINITY)`
    let q =
        FloatUser::filter(FloatUser::score.in_range(..=f64::NEG_INFINITY)).select(FloatUser::id);
    check_node_sql("L691", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_an_endless_range_starting_from_infinity(
) {
    let cx = Cx::arel().await;
    // `attribute.not_between(Float::INFINITY..)`
    let q = FloatUser::filter(FloatUser::score.not_in_range(f64::INFINITY..)).select(FloatUser::id);
    check_node_sql("L917", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_between_can_be_constructed_with_a_beginless_range_ending_in_infinity(
) {
    let cx = Cx::arel().await;
    // `attribute.not_between(..-Float::INFINITY)`
    let q = FloatUser::filter(FloatUser::score.not_in_range(..=f64::NEG_INFINITY))
        .select(FloatUser::id);
    check_node_sql("L924", &Sql::of(&q, cx.db().dialect()));
}

/// A float column for the rows whose range ends at `Float::INFINITY` (the statement is only compiled).
#[model(table_name = "users")]
pub struct FloatUser {
    pub id: Id<FloatUser>,
    pub score: f64,
}

/// `products.tags <op> '<Ruby array text>'`: Arel's `Contains` / `Overlaps` with an array operand, which it quotes as the
/// text of the Ruby array (`["foo", "bar"]`) and leaves uncast.
fn array_operator(op: &str, items: &[&str]) -> loco_orm::raw::RawCond {
    use loco_orm::raw::quoting::{quote_column_name, quote_string, quote_table_name};
    let array = format!(
        "[{}]",
        items
            .iter()
            .map(|i| format!("\"{i}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    loco_orm::raw::condition(&format!(
        "{}.{} {op} '{}'",
        quote_table_name("products"),
        quote_column_name("tags"),
        quote_string(&array)
    ))
}
