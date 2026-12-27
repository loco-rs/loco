//! `arel/visitors/to_sql_test.rb`: single nodes compiled by the generic visitor.
//! Rails records the node alone, so a port puts it in a query and the oracle
//! matches the fragment inside the captured statement.

use super::arel__attributes__attribute::FloatIdUser;
use loco_orm::sql::{infix, prefix};
use loco_orm_conformance::arel::{
    name_does_not_match, name_matches, Bar, Expr1, Foo, Product, Rate, User, UserStamp,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::SqlText;

/// `products` with a float price.
#[model(table_name = "products")]
pub struct FloatProduct {
    pub id: Id<Product>,
    pub price: Option<f64>,
}

/// `baz`, the table of a common table expression.
#[model(table_name = "baz")]
pub struct Baz {
    pub id: Id<Baz>,
}

/// The columns of `products` the operator rows name. Only compiled: the table has neither.
#[model(table_name = "products")]
pub struct NamedProduct {
    pub id: Id<Product>,
    pub name: Option<String>,
    pub active: Option<bool>,
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_equality_should_escape_strings() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.eq("Aaron Patterson")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_first()
{
    let cx = Cx::arel().await;
    let q = User::query()
        .order(User::id.desc().nulls_first())
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_last_reversed(
) {
    let cx = Cx::arel().await;
    let q = User::query()
        .order(User::id.desc().nulls_last())
        .reverse_order()
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_can_handle_three_dot_ranges() {
    let cx = Cx::arel().await;
    let range = User::id.in_range(Id::<User>::new(1)..Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(range).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_two_dot_ranges() {
    let cx = Cx::arel().await;
    let outside = User::id.not_in_range(Id::<User>::new(1)..=Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(outside).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_division(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::price / Decimal::new(5, 0));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_float() {
    let cx = Cx::arel().await;
    let q = FloatProduct::filter(FloatProduct::price.eq(2.14)).select(FloatProduct::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_date() {
    let cx = Cx::arel().await;
    // Rails compares with `Date.today` and inlines it. The oracle's trace was recorded
    // on 2026-12-02, and the bound value must equal that literal (D73).
    let day = Date::from_ymd_opt(2026, 12, 2).expect("date");
    let q = User::filter(User::created_at.eq(day)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().order(User::id.desc()).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_first_reversed(
) {
    let cx = Cx::arel().await;
    let q = User::query()
        .order(User::id.desc().nulls_first())
        .reverse_order()
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let ids = [1, 2, 3].map(Id::<User>::new);
    let q = User::filter(User::id.in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_should_return_1_0_when_empty_right_which_is_always_false(
) {
    let cx = Cx::arel().await;
    let none: [Id<User>; 0] = [];
    // A constant condition is dropped from `WHERE`; projecting it keeps it in the SQL.
    let q = User::query().select(User::id.in_list(none));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_can_handle_ranges_bounded_by_infinity(
) {
    let cx = Cx::arel().await;
    const INFINITY: f64 = f64::INFINITY;
    // A key has no infinite value; a float `id` has.
    for cond in [
        FloatIdUser::id.in_range(1.0..=INFINITY),
        FloatIdUser::id.in_range(-INFINITY..=3.0),
        FloatIdUser::id.in_range(-INFINITY..3.0),
        FloatIdUser::id.in_range(-INFINITY..=INFINITY),
    ] {
        let (rows, sql) = capture(FloatIdUser::query().select(cond).all().on(cx.db())).await;
        rows.expect("query");
        check_sql("L18", &sql);
    }
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_addition(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::price + Decimal::new(6, 0));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_subtraction(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::price - Decimal::new(7, 0));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let ids = [1, 2, 3].map(Id::<User>::new);
    let q = User::filter(User::id.not_in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_should_return_1_1_when_empty_right_which_is_always_true(
) {
    let cx = Cx::arel().await;
    let none: [Id<User>; 0] = [];
    let q = User::query().select(User::id.not_in_list(none));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_three_dot_ranges() {
    let cx = Cx::arel().await;
    let outside = User::id.not_in_range(Id::<User>::new(1)..Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(outside).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_ranges_bounded_by_infinity(
) {
    let cx = Cx::arel().await;
    const INFINITY: f64 = f64::INFINITY;
    for cond in [
        FloatIdUser::id.not_in_range(1.0..=INFINITY),
        FloatIdUser::id.not_in_range(-INFINITY..=3.0),
        FloatIdUser::id.not_in_range(-INFINITY..3.0),
        FloatIdUser::id.not_in_range(-INFINITY..=INFINITY),
    ] {
        let (rows, sql) = capture(FloatIdUser::query().select(cond).all().on(cx.db())).await;
        rows.expect("query");
        check_sql("L18", &sql);
    }
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isnotdistinctfrom_should_construct_a_valid_generic_sql_statement(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from("Aaron Patterson"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isnotdistinctfrom_should_handle_nil()
{
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_not_distinct_from(None::<String>));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_matches_should_know_how_to_visit() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_matches("foo%"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_matches_can_handle_escape() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_matches(LikePattern::new("foo!%").escape('!')));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_doesnotmatch_should_know_how_to_visit(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(name_does_not_match("foo%"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_doesnotmatch_can_handle_escape() {
    let cx = Cx::arel().await;
    let q = User::query().select(name_does_not_match(LikePattern::new("foo!%").escape('!')));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_ordering_should_handle_nulls_last() {
    let cx = Cx::arel().await;
    let q = User::query()
        .select(User::id)
        .order(User::id.desc().nulls_last());
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_concatenation(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(concat((User::name, User::name)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_supports_extended_case_expressions(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(
        case()
            .when(User::name.in_list(["foo", "bar"]), 1_i64)
            .otherwise(0_i64),
    );
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_can_handle_two_dot_ranges() {
    let cx = Cx::arel().await;
    let range = User::id.in_range(Id::<User>::new(1)..=Id::<User>::new(3));
    let (rows, sql) = capture(User::filter(range).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_constants_should_handle_true() {
    let cx = Cx::arel().await;
    // Rails compiles `Nodes::True` alone. A constant filter is dropped before
    // rendering, so the port keeps it in a `CASE` arm.
    let q = User::query().select(case().when(Cond::<User>::always(), User::id).end());
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_constants_should_handle_false() {
    let cx = Cx::arel().await;
    let q = User::query().select(case().when(Cond::<User>::never(), User::id).end());
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_supports_simple_case_expressions(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(case_of(User::name).when("foo", 1_i64).otherwise(0_i64));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_works_without_default_branch() {
    let cx = Cx::arel().await;
    let q = User::query().select(case_of(User::name).when("foo", 1_i64).end());
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_allows_chaining_multiple_conditions(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(
        case_of(User::name)
            .when("foo", 1_i64)
            .when("bar", 2_i64)
            .otherwise(0_i64),
    );
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_supports_when_with_two_arguments_and_no_then(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(
        case_of(User::name)
            .when("foo", 1_i64)
            .when("bar", 0_i64)
            .end(),
    );
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_case_can_be_chained_as_a_predicate()
{
    let cx = Cx::arel().await;
    let q = User::query().select(case_of(User::name).when("foo", "bar").otherwise("baz"));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_with_handles_cte_nodes() {
    let cx = Cx::arel().await;
    let q =
        Query::<Expr1>::cte(Bar::query().select((Bar::id, Bar::score))).filter(Expr1::score.gt(5));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_cte_handles_ctes_with_no_materialized_modifier(
) {
    let cx = Cx::arel().await;
    // Arel compiles the bare node; a common table only exists inside a statement,
    // so the recorded text is the `WITH` entry of this one.
    let q = Query::<Foo>::cte(Bar::query().select((Bar::id, Bar::score)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_cte_handles_ctes_with_a_materialized_modifier(
) {
    let cx = Cx::arel().await;
    let q = Query::<Foo>::cte_materialized(Bar::query().select((Bar::id, Bar::score)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_cte_handles_ctes_with_a_not_materialized_modifier(
) {
    let cx = Cx::arel().await;
    let q = Query::<Foo>::cte_not_materialized(Bar::query().select((Bar::id, Bar::score)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

/// `users.id IN (subquery)`: the node of the four "can handle subqueries" rows.
/// Arel projects the bare name (`project(:id)`); a typed select names the column
/// of its table. Answers what [`id_where`] answers.
async fn id_in_users_where(cx: &Cx, cond: Cond<User>, negated: bool, key: &str) -> bool {
    let subquery = User::filter(cond).select(User::id);
    let node = if negated {
        User::id.not_in_query(subquery)
    } else {
        User::id.in_query(subquery)
    };
    let q = User::filter(node).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql(key, &sql);
    cx.db()
        .prepared_statements()
        .iter()
        .any(|kept| kept == sql.only())
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_can_handle_subqueries() {
    let cx = Cx::arel().await;
    id_in_users_where(&cx, User::name.eq("Aaron"), false, "L18").await;
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_subqueries() {
    let cx = Cx::arel().await;
    id_in_users_where(&cx, User::name.eq("Aaron"), true, "L18").await;
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_matches_can_handle_subqueries() {
    let cx = Cx::arel().await;
    id_in_users_where(&cx, name_matches("foo%"), false, "L18").await;
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_doesnotmatch_can_handle_subqueries()
{
    let cx = Cx::arel().await;
    id_in_users_where(&cx, name_does_not_match("foo%"), false, "L18").await;
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_multiplication(
) {
    let cx = Cx::arel().await;
    // Rails compiles the node alone; a query that reads two tables joins them.
    let q = Product::query()
        .join_on::<Rate, _, _>(Rate::product_id.eq(Product::id))
        .select(Product::price * Rate::rate);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_datetime() {
    let cx = Cx::arel().await;
    // Rails compares with `DateTime.now`, which the trace marks volatile. The pinned trace
    // recorded 2026-12-02 17:01:52; the port binds that instant, and `check_sql_pinned`
    // compares the statement and the bound value against the recorded literal.
    let at = NaiveDateTime::new(
        Date::from_ymd_opt(2026, 12, 2).expect("date"),
        Time::from_hms_opt(17, 1, 52).expect("time"),
    );
    let q = UserStamp::filter(UserStamp::created_at.eq(at)).select(UserStamp::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql_pinned("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isnotdistinctfrom_should_handle_column_names_on_both_sides(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::first_name.is_not_distinct_from(User::last_name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isdistinctfrom_should_handle_column_names_on_both_sides(
) {
    let cx = Cx::arel().await;
    let q = User::query().select(User::first_name.is_distinct_from(User::last_name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_isdistinctfrom_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::name.is_distinct_from(None::<String>));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwiseand(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.bit_and(16));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwiseor(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.bit_or(16));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwiseshiftleft(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.shift_left(4));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_bitwiseshiftright(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.shift_right(4));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unaryoperation_should_handle_bitwisenot(
) {
    let cx = Cx::arel().await;
    let q = Product::query().select(Product::bitmap.bit_not());
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

// ---- D575: rows once n/a(R12), whose node has a typed form ------------------------------------

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_equality_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::name.is_null()).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_apply_not_to_the_whole_expression()
{
    let cx = Cx::arel().await;
    let both = User::id.eq(Id::<User>::new(10)) & User::id.eq(Id::<User>::new(11));
    let (rows, sql) = capture(User::filter(!both).select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

/// Runs `cond` as `SELECT users.id FROM users WHERE <cond>` and judges the SQL against `key`. Answers
/// whether the connection keeps it as a prepared statement (Rails' `collector.preparable`).
async fn id_where(cx: &Cx, cond: Cond<User>, key: &str) -> bool {
    let q = User::filter(cond).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql(key, &sql);
    cx.db()
        .prepared_statements()
        .iter()
        .any(|kept| kept == sql.only())
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_arel_nodes_and() {
    let cx = Cx::arel().await;
    id_where(
        &cx,
        User::id.eq(Id::<User>::new(10)) & User::id.eq(Id::<User>::new(11)),
        "L18",
    )
    .await;
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_arel_nodes_or() {
    let cx = Cx::arel().await;
    id_where(
        &cx,
        User::id.eq(Id::<User>::new(10)) | User::id.eq(Id::<User>::new(11)),
        "L18",
    )
    .await;
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_is_not_preparable_when_an_array()
{
    let cx = Cx::arel().await;
    let kept = id_where(
        &cx,
        User::id.in_list([1, 2, 3].map(Id::<User>::new)),
        "L548",
    )
    .await;
    check("L549", &kept);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_in_is_preparable_when_a_subselect() {
    let cx = Cx::arel().await;
    let kept = id_in_users_where(&cx, User::name.eq("Aaron"), false, "L558").await;
    check("L559", &kept);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_is_not_preparable_when_an_array(
) {
    let cx = Cx::arel().await;
    let kept = id_where(
        &cx,
        User::id.not_in_list([1, 2, 3].map(Id::<User>::new)),
        "L744",
    )
    .await;
    check("L745", &kept);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_is_preparable_when_a_subselect(
) {
    let cx = Cx::arel().await;
    let kept = id_in_users_where(&cx, User::name.eq("Aaron"), true, "L754").await;
    check("L755", &kept);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notequal_should_handle_nil() {
    let cx = Cx::arel().await;
    id_where(&cx, User::name.is_not_null(), "L18").await;
}

// ---- unit XI (D2807 follow-up): single nodes a typed statement contains --------------------------------------------

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_nilclass() {
    let cx = Cx::arel().await;
    // `Nodes.build_quoted(nil)`
    let q = User::filter(loco_orm::raw::condition("name IS ?").bind_null()).select(User::id);
    let text = q.to_sql_inline(cx.db().dialect()).expect("inline");
    let value = text.split_once(" IS ").expect("condition").1;
    check_sql(
        "L363",
        &Sql::of(&SqlText(value.to_owned()), cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_integer() {
    let cx = Cx::arel().await;
    let q = User::filter(User::karma.eq(8_787_878_092_i64)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L338", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_set() {
    let cx = Cx::arel().await;
    // `Set.new([1, 2])`
    let ids = std::collections::BTreeSet::from([Id::<User>::new(1), Id::new(2)]);
    let q = User::filter(User::id.in_list(ids)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L346", &sql);
    check_held(
        "L346",
        &["assert_equal"],
        sql.binds_of(0) == [loco_orm::Value::I64(1), loco_orm::Value::I64(2)],
    );
}

// ---- Nodes::BoundSqlLiteral (unit XP, D3511): `Arel.sql(text, *binds, **named)` is
// `raw::condition(text)` with `bind` / `bind_named` / `bind_list`; the fragment is compiled in
// a query over `users` and matched inside its statement. ----

/// The statement a raw condition compiles to in a query over `users` (not run: a placeholder
/// Rails leaves as text is not a bind).
fn bound(cx: &Cx, condition: loco_orm::raw::RawCond) -> loco_orm_conformance::sql::Sql {
    loco_orm_conformance::sql::Sql::of(
        &User::query().filter(condition).select(User::id),
        cx.db().dialect(),
    )
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_works_with_positional_binds(
) {
    let cx = Cx::arel().await;
    // `BoundSqlLiteral.new("id = ?", [1], {})`
    let sql = bound(&cx, loco_orm::raw::condition("id = ?").bind(1_i64));
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_works_with_named_binds(
) {
    let cx = Cx::arel().await;
    // `BoundSqlLiteral.new("id = :id", [], { id: 1 })`
    let sql = bound(
        &cx,
        loco_orm::raw::condition("id = :id").bind_named("id", 1_i64),
    );
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_will_only_consider_named_binds_starting_with_a_letter(
) {
    let cx = Cx::arel().await;
    // `BoundSqlLiteral.new("id = :0abc", [], { "0abc": 1 })`: `:0abc` is text, not a bind.
    let sql = bound(
        &cx,
        loco_orm::raw::condition("id = :0abc").bind_named("0abc", 1_i64),
    );
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_works_with_array_values(
) {
    let cx = Cx::arel().await;
    // `BoundSqlLiteral.new("id IN (?)", [[1, 2, 3]], {})`
    let sql = bound(
        &cx,
        loco_orm::raw::condition("id IN (?)").bind_list([1_i64, 2, 3]),
    );
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_ignores_excess_named_parameters(
) {
    let cx = Cx::arel().await;
    // `BoundSqlLiteral.new("id = :id", [], { foo: 2, id: 1, bar: 3 })`
    let sql = bound(
        &cx,
        loco_orm::raw::condition("id = :id")
            .bind_named("foo", 2_i64)
            .bind_named("id", 1_i64)
            .bind_named("bar", 3_i64),
    );
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_supports_other_bound_literals_as_binds(
) {
    use loco_orm::raw::{condition, ListItem};
    let cx = Cx::arel().await;
    // `Arel.sql("?", [1, 2, Arel.sql("?", 3)])`: a list whose last item is a bound literal of its
    // own; compiled as `id IN (?, ?, ?)` so the fragment sits in a condition.
    let items: [ListItem; 3] = [
        1_i64.into(),
        2_i64.into(),
        condition("?").bind(3_i64).into(),
    ];
    let sql = bound(&cx, condition("id IN (?)").bind_items(items));
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_table_should_compile_literal_sql() {
    let cx = Cx::arel().await;
    // `Table.new Arel.sql("generate_series(4, 2)")`: a table that is SQL text is `from_raw`;
    // the statement is compiled, not run, and the fragment matched inside it (D3513).
    let q = User::query()
        .from_raw("generate_series(4, 2)")
        .select(User::id);
    check_sql(
        "L18",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

// ---- Text-named common tables (unit XP, D3515): `with_text_cte*` names a CTE by text, no column list. ----

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_with_handles_table_aliases() {
    let cx = Cx::arel().await;
    // `Table.new(:foo).project(Arel.star).from(Arel.sql("expr2"))` with `expr1` over bar and
    // `expr2` over baz.
    let q = Foo::query()
        .from_raw("expr2")
        .select(loco_orm::sql::raw_expr::<i64>("*"))
        .with_text_cte(
            "expr1",
            Bar::query().select(loco_orm::sql::raw_expr::<i64>("*")),
        )
        .with_text_cte(
            "expr2",
            Baz::query().select(loco_orm::sql::raw_expr::<i64>("*")),
        );
    check_sql(
        "L18",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_withrecursive_handles_table_aliases()
{
    let cx = Cx::arel().await;
    let q = Foo::query()
        .from_raw("expr1")
        .select(loco_orm::sql::raw_expr::<i64>("*"))
        .with_text_cte_recursive(
            "expr1",
            Bar::query().select(loco_orm::sql::raw_expr::<i64>("*")),
        );
    check_sql(
        "L18",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

// ---- BoundSqlLiteral refusals (unit XP, D3515): `RawCond::literal()` makes Arel's checks, as
// `BoundSqlLiteral.new` does when it is built; `check_raises` reads the trace's `raises`. ----

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_refuses_mixed_binds()
{
    let _cx = Cx::arel().await;
    let r = loco_orm::raw::condition("id = ? AND name = :name")
        .bind(1_i64)
        .bind_named("name", "Aaron".to_owned())
        .literal();
    check_raises("L805", &r);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_requires_positional_binds_to_match_the_placeholders(
) {
    let _cx = Cx::arel().await;
    let two = loco_orm::raw::condition("id IN (?, ?, ?)")
        .bind(1_i64)
        .bind(2_i64)
        .literal();
    check_raises("L811", &two);
    let four = loco_orm::raw::condition("id IN (?, ?, ?)")
        .bind(1_i64)
        .bind(2_i64)
        .bind(3_i64)
        .bind(4_i64)
        .literal();
    check_raises("L815", &four);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_requires_all_named_bind_params_to_be_supplied(
) {
    let _cx = Cx::arel().await;
    let r = loco_orm::raw::condition("id IN (:foo, :bar)")
        .bind_named("foo", 1_i64)
        .literal();
    check_raises("L821", &r);
}

// ---- Aggregates over `*` (unit XP, D3520): `raw_expr("*")` is an expression the aggregates take. ----

macro_rules! star {
    () => {
        loco_orm::sql::raw_expr::<i64>("*")
    };
}

macro_rules! function_sql {
    ($cx:expr, $e:expr) => {
        loco_orm_conformance::sql::Sql::of(&loco_orm::sql::select($e), $cx.db().dialect())
    };
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_built_in_functions() {
    let cx = Cx::arel().await;
    use loco_orm::sql::{avg, count, max, min, sum};
    check_sql("L18", &function_sql!(cx, count()));
    check_sql(
        "L18",
        &function_sql!(cx, sum(loco_orm::sql::raw_expr::<loco_orm::Decimal>("*"))),
    );
    check_sql("L18", &function_sql!(cx, max(star!())));
    check_sql("L18", &function_sql!(cx, min(star!())));
    check_sql("L18", &function_sql!(cx, avg(star!())));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_built_in_functions_operating_on_distinct_values(
) {
    let cx = Cx::arel().await;
    use loco_orm::sql::{avg_distinct, count_distinct, max_distinct, min_distinct, sum_distinct};
    check_sql("L18", &function_sql!(cx, count_distinct(star!())));
    check_sql(
        "L18",
        &function_sql!(
            cx,
            sum_distinct(loco_orm::sql::raw_expr::<loco_orm::Decimal>("*"))
        ),
    );
    check_sql("L18", &function_sql!(cx, max_distinct(star!())));
    check_sql("L18", &function_sql!(cx, min_distinct(star!())));
    check_sql("L18", &function_sql!(cx, avg_distinct(star!())));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_works_with_bindparams() {
    let cx = Cx::arel().await;
    // `Nodes::BindParam.new(1)`
    let q = loco_orm::sql::select(loco_orm::sql::val(1_i64));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_not_quote_sql_literals() {
    let cx = Cx::arel().await;
    // `@table[Arel.star]`: `"users".*`
    let (rows, sql) = capture(User::query().all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_named_functions() {
    let cx = Cx::arel().await;
    // `NamedFunction.new("omg", [Arel.star])`
    let q = loco_orm::sql::select(loco_orm::sql::function("omg", [star!()]));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_chain_predications_on_named_functions(
) {
    let cx = Cx::arel().await;
    // `function.eq(2)`
    let f = loco_orm::sql::function("omg", [star!()]);
    let q = User::query().filter(f.eq(2_i64)).select(User::id);
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_handle_nil_with_named_functions() {
    let cx = Cx::arel().await;
    // `function.eq(nil)`
    let f = loco_orm::sql::function("omg", [star!()]);
    let q = User::query().filter(f.is_null()).select(User::id);
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_works_with_lists() {
    let cx = Cx::arel().await;
    // `NamedFunction.new("omg", [Arel.star, Arel.star])`
    let q = loco_orm::sql::select(loco_orm::sql::function("omg", [star!(), star!()]));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_does_not_quote_bindparams_used_as_part_of_a_valueslist(
) {
    let cx = Cx::arel().await;
    // `ValuesList.new([[BindParam.new(1)]])`: the placeholder is not quoted
    let (n, sql) = capture(User::new().set(User::id, Id::new(1)).insert().on(cx.db())).await;
    n.expect("insert");
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_not() {
    let cx = Cx::arel().await;
    // `Nodes::Not.new(Arel.sql("foo"))`
    let cond: loco_orm::Cond<User> = !loco_orm::raw::condition("foo").cond::<User>();
    let q = User::filter(cond).select(User::id);
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_boundsqlliteral_quotes_nested_arrays(
) {
    let cx = Cx::arel().await;
    use loco_orm::raw::{condition, ListItem};
    // `BoundSqlLiteral.new("id IN (?)", [[1, [2, 3], inner_literal]], {})`, then `[[1, [2, 3]]]`
    let inner = condition("? * 2").bind(4_i64);
    let items: [ListItem; 3] = [1_i64.into(), vec![2_i64, 3].into(), inner.into()];
    check_sql("L18", &bound(&cx, condition("id IN (?)").bind_items(items)));
    let pair: [ListItem; 2] = [1_i64.into(), vec![2_i64, 3].into()];
    check_sql("L18", &bound(&cx, condition("id IN (?)").bind_items(pair)));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_table_should_compile_arel_nodes() {
    let cx = Cx::arel().await;
    // `NamedFunction.new("generate_series", [4, 2])`
    // The arguments are text: a value would be a placeholder.
    let args = ["4", "2"].map(loco_orm::sql::raw_expr::<i64>);
    let q = User::query().select(loco_orm::sql::function::<i64>("generate_series", args));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_fragments_joins_subexpressions() {
    let cx = Cx::arel().await;
    // `Fragments.new([Arel.sql("SELECT foo, bar"), Arel.sql(" FROM customers")])`
    let q =
        loco_orm::raw::condition("SELECT foo, bar") + loco_orm::raw::condition(" FROM customers");
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_fragments_can_be_built_by_adding_sql_fragments_one_at_a_time(
) {
    let cx = Cx::arel().await;
    // `sql = Arel.sql("SELECT foo, bar"); sql += Arel.sql("FROM customers"); sql += Arel.sql("GROUP BY foo")`
    let q =
        loco_orm::raw::condition("SELECT foo, bar") + loco_orm::raw::condition("FROM customers");
    let q = q + loco_orm::raw::condition("GROUP BY foo");
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

// ---- Nodes a declared model or a raw fragment writes ---------------------------------------------------------------

/// `users` with a text key.
#[model(table_name = "users")]
pub struct TextKeyUser {
    #[primary_key]
    pub id: String,
}

loco_orm::alias!(
    /// `Table.new(:users).alias("zomgusers")`
    pub ZomgUsers = TextKeyUser as "zomgusers"
);

/// `users` with a number for a name.
#[model(table_name = "users")]
pub struct NumberNameUser {
    pub id: Id<NumberNameUser>,
    pub name: i64,
}

/// `users` with an array for a name.
#[model(table_name = "users")]
pub struct ArrayNameUser {
    pub id: Id<ArrayNameUser>,
    pub name: Vec<String>,
}

/// Declares the name `bar`.
#[model(table_name = "answers")]
pub struct Answer {
    pub id: Id<Answer>,
    pub bar: String,
}

/// The statement with its values written in place, as Arel writes a quoted value.
fn inline(cx: &Cx, text: loco_orm::Result<String>) -> Sql {
    Sql::of(&SqlText(text.expect("inline")), cx.db().dialect())
}

/// A column's quoted name, for a fragment with an operator loco-orm has no method for.
fn quoted(table: &str, column: &str) -> String {
    use loco_orm::raw::quoting::{quote_column_name, quote_table_name};
    format!("{}.{}", quote_table_name(table), quote_column_name(column))
}

/// `assert_raises(NotImplementedError)` on the database that has no such operator: nothing may be rendered.
fn check_refused(cx: &Cx, key: &str, sql: &Sql) {
    if cx.db().dialect() == loco_orm::Dialect::Sqlite {
        check_held(key, &["assert"], sql.statements.is_empty());
    }
}

/// `inline`, or no statement when the database has no such operator.
fn inline_or_refused(cx: &Cx, text: loco_orm::Result<String>) -> Sql {
    match text {
        Err(loco_orm::Error::Unsupported { .. }) => Sql::default(),
        text => inline(cx, text),
    }
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_quote_limit_without_column_type_coercion(
) {
    let cx = Cx::arel().await;
    // `table.where(table[:name].eq(0)).take(1)`
    let q = NumberNameUser::filter(NumberNameUser::name.eq(0)).limit(1);
    let text = q.to_sql_inline(cx.db().dialect()).expect("inline");
    check_match("L302", &text, r#"WHERE "users"."name" = 0 LIMIT 1"#);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_as() {
    let cx = Cx::arel().await;
    // `Nodes::As.new(Arel.sql("foo"), Arel.sql("bar"))`: the name comes from a declared column.
    let q = User::query().select(loco_orm::sql::raw_expr::<String>("foo").as_(Answer::bar));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_should_visit_arel_nodes_assignment() {
    let cx = Cx::arel().await;
    // `Assignment.new(UnqualifiedColumn.new(id), UnqualifiedColumn.new(id))`: a typed column on the right side is
    // written with its table, so the assignment is text.
    let id = loco_orm::raw::quoting::quote_column_name("id");
    let q = loco_orm::raw::update("users").set_sql(&format!("{id} = {id}"));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_contains(
) {
    let cx = Cx::arel().await;
    if rails_skipped() {
        return;
    }
    let q = ArrayNameUser::filter(ArrayNameUser::name.contains(ArrayNameUser::name))
        .select(ArrayNameUser::id);
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_overlaps(
) {
    let cx = Cx::arel().await;
    if rails_skipped() {
        return;
    }
    let q = ArrayNameUser::filter(ArrayNameUser::name.overlaps(ArrayNameUser::name))
        .select(ArrayNameUser::id);
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_infixoperation_should_handle_arbitrary_operators(
) {
    let cx = Cx::arel().await;
    // `InfixOperation.new("&&", products[:name], products[:name])`
    let q = NamedProduct::query().select(infix::<bool, _, _, _>(
        NamedProduct::name,
        "&&",
        NamedProduct::name,
    ));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_unaryoperation_should_handle_arbitrary_operators(
) {
    let cx = Cx::arel().await;
    // `UnaryOperation.new("!", products[:active])`
    let q = NamedProduct::query().select(prefix::<bool, _>("!", NamedProduct::active));
    check_sql("L18", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_table_should_compile_node_names() {
    let cx = Cx::arel().await;
    // `Table.new(:users).alias("zomgusers")[:id].eq "3"`
    let q = TextKeyUser::query()
        .from_alias::<ZomgUsers>()
        .filter(TextKeyUser::id.eq("3"));
    check_sql("L18", &inline(&cx, q.to_sql_inline(cx.db().dialect())));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_tablealias_should_use_the_underlying_table_for_checking_columns(
) {
    let cx = Cx::arel().await;
    // `Table.new(:users).alias("zomgusers")[:id].eq "3"`: the value is written as the type of `users.id`.
    let q = TextKeyUser::query()
        .from_alias::<ZomgUsers>()
        .filter(TextKeyUser::id.eq("3"));
    check_sql("L18", &inline(&cx, q.to_sql_inline(cx.db().dialect())));
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_distinct_on_raises_not_implemented_error()
{
    let cx = Cx::arel().await;
    // `core.set_quantifier = DistinctOn.new(Arel.sql("aaron"))`: PostgreSQL writes it, SQLite refuses it.
    let q = loco_orm::raw::select_text().distinct_on_sql("aaron");
    let sql = Sql::try_of(&q, cx.db().dialect());
    check_refused(&cx, "L896", &sql);
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_regexp_raises_not_implemented_error()
{
    let cx = Cx::arel().await;
    // `Nodes::Regexp.new(table[:name], Nodes.build_quoted("foo%"))`: PostgreSQL writes it, SQLite refuses it.
    let q = User::filter(User::name.regexp("foo%")).select(User::id);
    let sql = inline_or_refused(&cx, q.to_sql_inline(cx.db().dialect()));
    check_refused(&cx, "L906", &sql);
    check_sql("L18", &sql);
}

#[tokio::test]
async fn arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notregexp_raises_not_implemented_error(
) {
    let cx = Cx::arel().await;
    // `Nodes::NotRegexp.new(table[:name], Nodes.build_quoted("foo%"))`: PostgreSQL writes it, SQLite refuses it.
    let q = User::filter(User::name.not_regexp("foo%")).select(User::id);
    let sql = inline_or_refused(&cx, q.to_sql_inline(cx.db().dialect()));
    check_refused(&cx, "L916", &sql);
    check_sql("L18", &sql);
}
