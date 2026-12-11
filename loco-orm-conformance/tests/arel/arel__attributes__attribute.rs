//! `arel/attributes/attribute_test.rb`. Arel builds `Table.new(:users)` queries and
//! compares `to_sql`; a port runs the same query on the `FakeRecord` tables and
//! compares the captured statement.

use loco_orm_conformance::arel::{name_does_not_match, name_matches, Product, User};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.is_not_null()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L27", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.is_null()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L412", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_maximum_should_generate_proper_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(max(User::id)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L337", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_minimum_should_generate_proper_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(min(User::id)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L353", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_asc_should_generate_asc_in_sql() {
    let cx = Cx::arel().await;
    let q = User::query().order_by(User::id.asc()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L1063", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.gt(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    // Rails inlines `10`; loco-orm binds it (sql-equivalences.toml: bind-vs-literal).
    check_sql("L75", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_desc_should_generate_desc_in_sql() {
    let cx = Cx::arel().await;
    let q = User::query().order_by(User::id.desc()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L1079", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_in_should_generate_in_in_sql() {
    let cx = Cx::arel().await;
    let ids = [1, 2, 3].map(Id::<User>::new);
    let q = User::filter(User::id.in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L762", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let any = Cond::any_of([1, 2].map(|n| User::id.le(Id::<User>::new(n))));
    let (rows, sql) = capture(User::filter(any).select(User::id).all(cx.db())).await;
    rows.expect("query");
    // Rails wraps the ORs in parentheses and inlines the bounds.
    check_sql("L290", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let all = User::id.le(Id::<User>::new(1)) & User::id.le(Id::<User>::new(2));
    let (rows, sql) = capture(User::filter(all).select(User::id).all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    // Rails records only the predicate, with the union in doubled parentheses.
    check_sql("L965", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let by_name = User::filter(User::name.gt("fake_name")).select(User::id);
    let (rows, sql) = capture(by_name.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L129", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.ge(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L145", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gteq_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.ge("fake_name")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L188", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.lt(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L204", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lt_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.lt("fake_name")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L247", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.le(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L263", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_lteq_should_accept_various_data_types() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.le("fake_name")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L272", &sql);
    // The `created_at` assertion (`Time.now`, inlined at recording time) is not ported;
    // see `test_gt_should_accept_various_data_types`.
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L794", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_not_in_should_generate_not_in_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.not_in_list([1, 2, 3].map(Id::<User>::new))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L1047", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_equality_to_sql_should_produce_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(1))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L1118", &sql);
}

// `!=` rows (D74 `not-equal-spelling`): loco-orm writes `<>`.

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.ne(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L59", &sql);
}

// `matches` rows. Arel's `matches` is `ILIKE` on PostgreSQL and `LIKE` on SQLite;
// loco-orm's `ilike` is the case-insensitive match on both.

#[tokio::test]
async fn arel__attributes__attribute__test_matches_should_generate_like_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(name_matches("%bacon%")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L476", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_any_should_generate_ors_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::any_of(["%chunky%", "%bacon%"].map(name_matches))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L492", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_matches_all_should_generate_ands_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(Cond::all_of(["%chunky%", "%bacon%"].map(name_matches))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L508", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_does_not_match_should_generate_not_like_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(name_does_not_match("%bacon%")).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L556", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_average_should_generate_the_proper_sql() {
    let cx = Cx::arel().await;
    let q = User::query().select(avg(User::id.raw()));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L321", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_sum_should_generate_the_proper_sql() {
    let cx = Cx::arel().await;
    let q = User::query().select(sum(User::id.raw()));
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L369", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_handle_comparing_with_a_subquery() {
    let cx = Cx::arel().await;
    // `karma` is an integer and `AVG` a double: a comparison widens (D81), `set` does not.
    let average = User::query().select(avg(User::karma));
    let q = User::filter(User::karma.gt(average.scalar()));
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
    let (rows, sql) = capture(q.all(cx.db())).await;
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
