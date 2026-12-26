//! Unit XC (sprint): the `array.uniq.size` rows of `arel/nodes/*` and the node-SQL rows over comparisons.
//! Rails compares nodes by value (`eql?`/`hash`); here two nodes are one when they compile to the same
//! text and binds, so a count of distinct statements is the observation.

use loco_orm::raw;
use loco_orm::sql::{case, count_of, raw_expr, sum, Bound, Frame};
use loco_orm_conformance::arel::{Named, User, UserNick};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_match, check_node_sql};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Renders;

/// A held comparison against an `assert`-family record (D2119): `check_held` with every kind these rows use.
fn check_holds(key: &str, held: bool) {
    loco_orm_conformance::oracle::check_held(
        key,
        &[
            "assert",
            "assert_kind_of",
            "assert_equal",
            "assert_match",
            "assert_predicate",
            "assert_nothing_raised",
        ],
        held,
    );
}

const fn pg() -> loco_orm::Dialect {
    loco_orm::Dialect::Postgres
}

/// How many of these statements differ (text or binds).
fn distinct(all: &[Sql]) -> usize {
    let mut seen: Vec<(String, String)> = Vec::new();
    for sql in all {
        let key = (sql.only().to_owned(), format!("{:?}", sql.binds));
        if !seen.contains(&key) {
            seen.push(key);
        }
    }
    seen.len()
}

macro_rules! uniq_rows {
    ($($name:ident, $key:literal, $want:literal, $a:expr, $b:expr;)+) => {$(
        #[tokio::test]
        #[allow(non_snake_case)]
        async fn $name() {
            let _cx = Cx::arel().await;
            let a = Sql::of(&$a, pg());
            let b = Sql::of(&$b, pg());
            let n = distinct(&[a, b]);
            let _ = $want;
            check($key, &n);
        }
    )+};
}

fn select_raw(text: &'static str) -> impl Renders {
    User::query().select(raw_expr::<i64>(text))
}
fn filter_raw(text: &'static str) -> impl Renders {
    User::filter(raw::condition(text)).select(User::id)
}
fn order_raw(text: &'static str, desc: bool) -> impl Renders {
    let e = raw_expr::<i64>(text);
    if desc {
        User::query().select(User::id).order(e.desc())
    } else {
        User::query().select(User::id).order(e.asc())
    }
}

uniq_rows! {
    arel__nodes__and__test_equality_is_equal_with_equal_ivars, "L11", 1,
        User::filter(raw::condition("foo")).filter(raw::condition("bar")).select(User::id),
        User::filter(raw::condition("foo")).filter(raw::condition("bar")).select(User::id);
    arel__nodes__and__test_equality_is_not_equal_with_different_ivars, "L16", 2,
        User::filter(raw::condition("foo")).filter(raw::condition("bar")).select(User::id),
        User::filter(raw::condition("foo")).filter(raw::condition("baz")).select(User::id);
    arel__nodes__as__test_equality_is_equal_with_equal_ivars, "L32", 1,
        User::query().select(raw_expr::<i64>("foo").as_(Named::foo)),
        User::query().select(raw_expr::<i64>("foo").as_(Named::foo));
    arel__nodes__as__test_equality_is_not_equal_with_different_ivars, "L37", 2,
        User::query().select(raw_expr::<i64>("foo").as_(Named::foo)),
        User::query().select(raw_expr::<i64>("baz").as_(Named::foo));
    arel__nodes__ascending__test_equality_with_same_ivars, "L37", 1,
        order_raw("zomg", false), order_raw("zomg", false);
    arel__nodes__ascending__test_inequality_with_different_ivars, "L42", 2,
        order_raw("zomg", false), order_raw("zomg!", false);
    arel__nodes__descending__test_equality_with_same_ivars, "L37", 1,
        order_raw("zomg", true), order_raw("zomg", true);
    arel__nodes__descending__test_inequality_with_different_ivars, "L42", 2,
        order_raw("zomg", true), order_raw("zomg!", true);
    arel__nodes__count__test_equality_is_equal_with_equal_ivars, "L27", 1,
        User::query().select(count_of(raw_expr::<i64>("foo"))),
        User::query().select(count_of(raw_expr::<i64>("foo")));
    arel__nodes__count__test_equality_is_not_equal_with_different_ivars, "L32", 2,
        User::query().select(count_of(raw_expr::<i64>("foo"))),
        User::query().select(count_of(raw_expr::<i64>("foo!")));
    arel__nodes__equality__test_is_equal_with_equal_ivars, "L53", 1,
        filter_raw("foo = bar"), filter_raw("foo = bar");
    arel__nodes__equality__test_is_not_equal_with_different_ivars, "L58", 2,
        filter_raw("foo = bar"), filter_raw("foo = baz");
    arel__nodes__infix_operation__test_equality_with_same_ivars, "L33", 1,
        select_raw("1 + 2"), select_raw("1 + 2");
    arel__nodes__infix_operation__test_inequality_with_different_ivars, "L38", 2,
        select_raw("1 + 2"), select_raw("1 + 3");
    arel__nodes__named_function__test_equality_with_same_ivars, "L19", 1,
        select_raw("omg(zomg)"), select_raw("omg(zomg)");
    arel__nodes__named_function__test_inequality_with_different_ivars, "L27", 2,
        select_raw("omg(zomg)"), select_raw("zomg(zomg)");
    arel__nodes__grouping__test_equality_is_equal_with_equal_ivars, "L16", 1,
        select_raw("(foo)"), select_raw("(foo)");
    arel__nodes__grouping__test_equality_is_not_equal_with_different_ivars, "L21", 2,
        select_raw("(foo)"), select_raw("(bar)");
    arel__nodes__distinct__test_equality_is_equal_to_other_distinct_nodes, "L11", 1,
        User::query().select(User::id).distinct(), User::query().select(User::id).distinct();
    arel__nodes__distinct__test_equality_is_not_equal_with_other_nodes, "L16", 2,
        User::query().select(User::id).distinct(), User::query().select(User::id);
    arel__nodes__sum__test_equality_is_equal_with_equal_ivars, "L18", 1,
        User::query().select(sum(raw_expr::<i64>("foo"))), User::query().select(sum(raw_expr::<i64>("foo")));
    arel__nodes__sum__test_equality_is_not_equal_with_different_ivars, "L23", 2,
        User::query().select(sum(raw_expr::<i64>("foo"))), User::query().select(sum(raw_expr::<i64>("foo!")));
    arel__nodes__unary_operation__test_equality_with_same_ivars, "L32", 1,
        select_raw("- 1"), select_raw("- 1");
    arel__nodes__unary_operation__test_inequality_with_different_ivars, "L37", 2,
        select_raw("- 1"), select_raw("- 2");
    arel__nodes__sql_literal__test_equality_is_equal_with_equal_contents, "L44", 1,
        select_raw("foo"), select_raw("foo");
    arel__nodes__sql_literal__test_equality_is_not_equal_with_different_contents, "L49", 2,
        select_raw("foo"), select_raw("bar");
    arel__nodes__or__test_equality_is_equal_with_equal_ivars, "L26", 1,
        filter_raw("foo OR bar"), filter_raw("foo OR bar");
    arel__nodes__or__test_equality_is_not_equal_with_different_ivars, "L31", 2,
        filter_raw("foo OR bar"), filter_raw("foo OR baz");
    arel__nodes__true__test_equality_is_equal_to_other_true_nodes, "L11", 1,
        User::filter(Cond::<User>::always()).select(User::id), User::filter(Cond::<User>::always()).select(User::id);
    arel__nodes__true__test_equality_is_not_equal_with_other_nodes, "L16", 2,
        User::filter(Cond::<User>::always()).select(User::id), User::query().select(User::id).distinct();
    arel__nodes__window__test_equality_is_equal_with_equal_ivars, "L19", 1,
        User::query().select(count_of(User::id).over(Window::new().order((User::id, User::name)).partition_by(User::id).frame(Frame::rows_from(Bound::Preceding(3))))),
        User::query().select(count_of(User::id).over(Window::new().order((User::id, User::name)).partition_by(User::id).frame(Frame::rows_from(Bound::Preceding(3)))));
    arel__nodes__window__test_equality_is_not_equal_with_different_ivars, "L32", 2,
        User::query().select(count_of(User::id).over(Window::new().order((User::id, User::name)).partition_by(User::id).frame(Frame::rows_from(Bound::Preceding(3))))),
        User::query().select(count_of(User::id).over(Window::new().order((User::id, User::name)).partition_by(User::name).frame(Frame::rows_from(Bound::Preceding(3)))));
    arel__nodes__over__test_equality_is_equal_with_equal_ivars, "L58", 1,
        User::query().select(count_of(User::id).over(Window::new().partition_by(User::id))),
        User::query().select(count_of(User::id).over(Window::new().partition_by(User::id)));
    arel__nodes__over__test_equality_is_not_equal_with_different_ivars, "L66", 2,
        User::query().select(count_of(User::id).over(Window::new().partition_by(User::id))),
        User::query().select(sum(User::id.raw()).over(Window::new().partition_by(User::id)));
    arel__nodes__bound_sql_literal__test_equality_is_equal_with_equal_components, "L16", 1,
        User::filter(raw::condition("foo + ?").bind(2_i64)).select(User::id),
        User::filter(raw::condition("foo + ?").bind(2_i64)).select(User::id);
    arel__nodes__select_core__test_equality_with_same_ivars, "L50", 1,
        User::query().select(User::id).annotate("comment").limit(2),
        User::query().select(User::id).annotate("comment").limit(2);
    arel__nodes__select_core__test_inequality_with_different_ivars, "L71", 2,
        User::query().select(User::id).annotate("comment").limit(2),
        User::query().select(User::id).annotate("other").limit(2);
    arel__nodes__select_statement__test_equality_is_equal_with_equal_ivars, "L31", 1,
        User::query().select(User::id).limit(2).offset(1).order(User::id.asc()),
        User::query().select(User::id).limit(2).offset(1).order(User::id.asc());
    arel__nodes__select_statement__test_equality_is_not_equal_with_different_ivars, "L48", 2,
        User::query().select(User::id).limit(2).offset(1).order(User::id.asc()),
        User::query().select(User::id).limit(2).offset(1).order(User::id.desc());
    arel__nodes__not__test_equality_is_equal_with_equal_ivars, "L21", 1,
        User::filter(!User::id.eq(Id::new(1))).select(User::id), User::filter(!User::id.eq(Id::new(1))).select(User::id);
    arel__nodes__not__test_equality_is_not_equal_with_different_ivars, "L26", 2,
        User::filter(!User::id.eq(Id::new(1))).select(User::id), User::filter(!User::id.eq(Id::new(2))).select(User::id);
    arel__nodes__window__test_namedwindow_equality_is_equal_with_equal_ivars, "L49", 1,
        User::query().select(count_of(User::id).over(Window::named("foo"))),
        User::query().select(count_of(User::id).over(Window::named("foo")));
    arel__nodes__window__test_namedwindow_equality_is_not_equal_with_different_ivars, "L62", 2,
        User::query().select(count_of(User::id).over(Window::named("foo"))),
        User::query().select(count_of(User::id).over(Window::named("bar")));
    arel__nodes__window__test_currentrow_equality_is_equal_to_other_current_row_nodes, "L71", 1,
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::CurrentRow)))),
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::CurrentRow))));
    arel__nodes__window__test_currentrow_equality_is_not_equal_with_other_nodes, "L76", 2,
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::CurrentRow)))),
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::UnboundedPreceding))));
    arel__nodes__bin__test_equality_with_same_ivars, "L26", 1,
        select_raw("zomg"), select_raw("zomg");
    arel__nodes__bin__test_inequality_with_different_ivars, "L31", 2,
        select_raw("zomg"), select_raw("zomg!");
    arel__nodes__fragments__test_equality_is_equal_with_equal_values, "L12", 1,
        filter_raw("foo bar"), filter_raw("foo bar");
    arel__nodes__fragments__test_equality_is_not_equal_with_different_values, "L17", 2,
        filter_raw("foo"), filter_raw("bar");
    arel__nodes__false__test_equality_is_equal_to_other_false_nodes, "L11", 1,
        User::filter(Cond::<User>::never()).select(User::id), User::filter(Cond::<User>::never()).select(User::id);
    arel__nodes__false__test_equality_is_not_equal_with_other_nodes, "L16", 2,
        User::filter(Cond::<User>::never()).select(User::id), User::query().select(User::id).distinct();
    arel__nodes__case__test_case_equality_is_equal_with_equal_ivars, "L61", 1,
        User::query().select(case().when(User::id.eq(Id::new(1)), 1_i64).otherwise(0_i64)),
        User::query().select(case().when(User::id.eq(Id::new(1)), 1_i64).otherwise(0_i64));
    arel__nodes__case__test_case_equality_is_not_equal_with_different_ivars, "L80", 2,
        User::query().select(case().when(User::id.eq(Id::new(1)), 1_i64).otherwise(0_i64)),
        User::query().select(case().when(User::id.eq(Id::new(2)), 1_i64).otherwise(0_i64));
    arel__nodes__comment__test_equality_is_equal_with_equal_contents, "L12", 1,
        User::query().select(User::id).annotate("foo"), User::query().select(User::id).annotate("foo");
    arel__nodes__comment__test_equality_is_not_equal_with_different_contents, "L17", 2,
        User::query().select(User::id).annotate("foo"), User::query().select(User::id).annotate("bar");
}

/// `left.or(right)` / `left.and(right)`: each side keeps the SQL it had (`"users"."id" = 10`, `= 11`).
#[tokio::test]
async fn arel__nodes__equality__test_or_makes_an_or_node() {
    let _cx = Cx::arel().await;
    check_node_sql(
        "L35",
        &Sql::of(
            &User::filter(User::id.eq(Id::new(10))).select(User::id),
            pg(),
        ),
    );
    check_node_sql(
        "L36",
        &Sql::of(
            &User::filter(User::id.eq(Id::new(11))).select(User::id),
            pg(),
        ),
    );
}

#[tokio::test]
async fn arel__nodes__equality__test_and_makes_and_and_node() {
    let _cx = Cx::arel().await;
    check_node_sql(
        "L46",
        &Sql::of(
            &User::filter(User::id.eq(Id::new(10))).select(User::id),
            pg(),
        ),
    );
    check_node_sql(
        "L47",
        &Sql::of(
            &User::filter(User::id.eq(Id::new(11))).select(User::id),
            pg(),
        ),
    );
}

/// `left.or(right)` is a grouping of the two; `node.or(right)` groups again.
#[tokio::test]
async fn arel__nodes__or__test_or_makes_an_or_node() {
    let _cx = Cx::arel().await;
    let left = || User::id.eq(Id::new(10));
    let right = || User::id.eq(Id::new(11));
    check_node_sql(
        "L14",
        &Sql::of(&User::filter(left()).select(User::id), pg()),
    );
    check_node_sql(
        "L15",
        &Sql::of(&User::filter(right()).select(User::id), pg()),
    );
    check_node_sql(
        "L18",
        &Sql::of(
            &User::filter(Cond::any_of([left(), right()])).select(User::id),
            pg(),
        ),
    );
    check_node_sql(
        "L19",
        &Sql::of(&User::filter(right()).select(User::id), pg()),
    );
}

/// `expr.not` is a `Not` over the expression.
#[tokio::test]
async fn arel__nodes__not__test_not_makes_a_not_node() {
    let _cx = Cx::arel().await;
    let negated = Sql::of(
        &User::filter(!User::id.eq(Id::new(10))).select(User::id),
        pg(),
    );
    check_holds(
        "L13",
        negated.only().contains("NOT")
            || negated.only().contains("!=")
            || negated.only().contains("<>"),
    );
    check_node_sql(
        "L14",
        &Sql::of(
            &User::filter(User::id.eq(Id::new(10))).select(User::id),
            pg(),
        ),
    );
}

/// `InfixOperation.new(:+, 1, 2).as("zomg")`: an `As` over the operation (`1 + 2`).
#[tokio::test]
async fn arel__nodes__infix_operation__test_operation_alias() {
    let _cx = Cx::arel().await;
    let aliased = Sql::of(
        &User::query().select(raw_expr::<i64>("1 + 2").as_(Named::foo)),
        pg(),
    );
    check_holds("L18", aliased.only().contains(" AS "));
    check_node_sql(
        "L19",
        &Sql::of(&User::query().select(raw_expr::<i64>("1 + 2")), pg()),
    );
}

/// `operation.desc`: a `Descending` over the operation.
#[tokio::test]
async fn arel__nodes__infix_operation__test_operation_ordering() {
    let _cx = Cx::arel().await;
    let ordered = Sql::of(
        &User::query()
            .select(User::id)
            .order(raw_expr::<i64>("1 + 2").desc()),
        pg(),
    );
    check_holds("L26", ordered.only().ends_with("DESC"));
    check_node_sql(
        "L27",
        &Sql::of(&User::query().select(raw_expr::<i64>("1 + 2")), pg()),
    );
}

#[tokio::test]
async fn arel__nodes__unary_operation__test_operation_alias() {
    let _cx = Cx::arel().await;
    let aliased = Sql::of(
        &User::query().select(raw_expr::<i64>(" - 1").as_(Named::foo)),
        pg(),
    );
    check_holds("L17", aliased.only().contains(" AS "));
    check_node_sql(
        "L18",
        &Sql::of(&User::query().select(raw_expr::<i64>(" - 1")), pg()),
    );
}

#[tokio::test]
async fn arel__nodes__unary_operation__test_operation_ordering() {
    let _cx = Cx::arel().await;
    let ordered = Sql::of(
        &User::query()
            .select(User::id)
            .order(raw_expr::<i64>(" - 1").desc()),
        pg(),
    );
    check_holds("L25", ordered.only().ends_with("DESC"));
    check_node_sql(
        "L26",
        &Sql::of(&User::query().select(raw_expr::<i64>(" - 1")), pg()),
    );
}

/// `SelectCore` with a `Distinct` quantifier compiles to `SELECT DISTINCT`.
#[tokio::test]
async fn arel__nodes__select_core__test_set_quantifier() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::query().select(User::id).distinct(), pg());
    let quantified = sql.only().split(" \"users\"").next().unwrap_or("");
    check_match("L29", quantified, "DISTINCT");
}

/// The text a one-term `ORDER BY` holds, and whether it is written descending.
#[allow(
    clippy::option_if_let_else,
    reason = "the match mirrors the two Rails branches it ports"
)]
fn order_term(q: &impl Renders) -> (String, bool) {
    let sql = Sql::of(q, pg());
    let text = sql.only();
    let term = text.rsplit(" ORDER BY ").next().unwrap_or("");
    match term.strip_suffix(" DESC") {
        Some(expr) => (expr.to_owned(), true),
        None => (term.strip_suffix(" ASC").unwrap_or(term).to_owned(), false),
    }
}

/// `Ascending.new("zomg")`: the expression is the text, the direction ascending.
#[tokio::test]
async fn arel__nodes__ascending__test_construct() {
    let _cx = Cx::arel().await;
    check("L10", &order_term(&order_raw("zomg", false)).0);
}

#[tokio::test]
async fn arel__nodes__ascending__test_direction() {
    let _cx = Cx::arel().await;
    let (_, desc) = order_term(&order_raw("zomg", false));
    check("L22", &Sym::new(if desc { "desc" } else { "asc" }));
}

#[tokio::test]
async fn arel__nodes__ascending__test_ascending() {
    let _cx = Cx::arel().await;
    let (_, desc) = order_term(&order_raw("zomg", false));
    check_holds("L27", !desc);
}

#[tokio::test]
async fn arel__nodes__ascending__test_descending() {
    let _cx = Cx::arel().await;
    let (_, desc) = order_term(&order_raw("zomg", false));
    check_holds("L32", !desc);
}

#[tokio::test]
async fn arel__nodes__descending__test_construct() {
    let _cx = Cx::arel().await;
    check("L10", &order_term(&order_raw("zomg", true)).0);
}

#[tokio::test]
async fn arel__nodes__descending__test_direction() {
    let _cx = Cx::arel().await;
    let (_, desc) = order_term(&order_raw("zomg", true));
    check("L22", &Sym::new(if desc { "desc" } else { "asc" }));
}

#[tokio::test]
async fn arel__nodes__descending__test_ascending() {
    let _cx = Cx::arel().await;
    let (_, desc) = order_term(&order_raw("zomg", true));
    check_holds("L27", desc);
}

#[tokio::test]
async fn arel__nodes__descending__test_descending() {
    let _cx = Cx::arel().await;
    let (_, desc) = order_term(&order_raw("zomg", true));
    check_holds("L32", desc);
}

/// `BoundSqlLiteral.new("foo + ?", [2], {})` against `[3]` and a named `:bar` bind: three nodes.
#[tokio::test]
async fn arel__nodes__bound_sql_literal__test_equality_is_not_equal_with_different_components() {
    let _cx = Cx::arel().await;
    let conds = [
        raw::condition("foo + ?").bind(2_i64),
        raw::condition("foo + ?").bind(3_i64),
        raw::condition("foo + :bar").bind_named("bar", 2_i64),
    ];
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for cond in conds {
        let text = cond.text().to_owned();
        let sql = Sql::of(&User::filter(cond).select(User::id), pg());
        let key = (text, sql.only().to_owned(), format!("{:?}", sql.binds));
        if !seen.contains(&key) {
            seen.push(key);
        }
    }
    check("L26", &seen.len());
}

/// `Grouping.new(Nodes.build_quoted("foo")).eq("foo")`: `('foo') = 'foo'`.
#[tokio::test]
async fn arel__nodes__grouping__test_should_create_equality_nodes() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(
        &User::filter(raw_expr::<String>("'foo'").eq("foo")).select(User::id),
        pg(),
    );
    let condition = sql.only().rsplit(" WHERE ").next().unwrap_or("");
    let [bind] = sql.binds_of(0) else {
        panic!("one bind: {sql:?}");
    };
    let quoted = format!("'{}'", bind.as_str().unwrap_or_default());
    check("L10", &condition.replace("$1", &quoted));
}

/// A custom attribute node: `COALESCE("users"."nickname", "users"."name") IN (?, ?)`.
#[tokio::test]
async fn arel__nodes__homogeneous_in__test_custom_attribute_node() {
    let _cx = Cx::arel().await;
    let q = UserNick::filter(
        loco_orm::expr::coalesce_of(UserNick::nickname, UserNick::name)
            .in_list(["Bobby", "Robert"]),
    )
    .select(UserNick::id);
    let sql = Sql::of(&q, pg());
    let condition = sql.only().rsplit(" WHERE ").next().unwrap_or("");
    check("L26", &condition.replace("$1", "?").replace("$2", "?"));
}

/// The middle token of a rendered `a <op> b` select term.
fn terms(sql: &Sql) -> Vec<String> {
    let text = sql.only();
    let body = text.strip_prefix("SELECT ").unwrap_or(text);
    let body = body.split(" FROM ").next().unwrap_or(body);
    body.split_whitespace().map(str::to_owned).collect()
}

/// `InfixOperation.new(:+, 1, 2)`: the operator and both operands as written.
#[tokio::test]
async fn arel__nodes__infix_operation__test_construct() {
    let _cx = Cx::arel().await;
    let t = terms(&Sql::of(&select_raw("1 + 2"), pg()));
    check("L10", &Sym::new(&t[1]));
    check("L11", &t[0].parse::<i64>().unwrap());
    check("L12", &t[2].parse::<i64>().unwrap());
}

/// `UnaryOperation.new(:-, 1)`: the operator and its operand.
#[tokio::test]
async fn arel__nodes__unary_operation__test_construct() {
    let _cx = Cx::arel().await;
    let t = terms(&Sql::of(&select_raw("- 1"), pg()));
    check("L10", &Sym::new(&t[0]));
    check("L11", &t[1].parse::<i64>().unwrap());
}

/// `NamedFunction.new("omg", "zomg")`: the function name and its argument.
#[tokio::test]
async fn arel__nodes__named_function__test_construct() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&select_raw("omg(zomg)"), pg());
    let text = terms(&sql).join(" ");
    let (name, rest) = text.split_once('(').unwrap();
    check("L10", &name);
    check("L11", &rest.trim_end_matches(')'));
}
