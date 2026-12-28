//! Unit XC (sprint): the `array.uniq.size` rows of `arel/nodes/*` and the node-SQL rows over comparisons.
//! Rails compares nodes by value (`eql?`/`hash`); here two nodes are one when they compile to the same
//! text and binds, so a count of distinct statements is the observation.

use loco_orm::model;
use loco_orm::raw;
use loco_orm::sql::{case, count_of, function, raw_expr, sum, val, Bound, Frame};
use loco_orm_conformance::arel::{Named, User, UserNick, UsersTop};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_match, check_node_sql, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::{Renders, SqlText};

/// The names the `As` nodes of these tests give their expression.
#[model(table_name = "users")]
pub struct Aliases {
    pub id: Id<Aliases>,
    pub bar: i64,
    pub baz: i64,
    pub zomg: i64,
}

/// `text` as a statement of its own, to compare it with the SQL of one recorded node.
pub fn text(text: impl Into<String>) -> Sql {
    Sql::of(&SqlText(text.into()), pg())
}

/// The statement `run` sends inside `unprepared_statement`, where loco-orm writes the values into the
/// text, as Arel does.
pub async fn written(cx: &Cx, run: impl std::future::Future) -> Sql {
    capture(cx.db().unprepared_statement(run)).await.1
}

/// The condition of the only `WHERE` of `sql`.
fn condition(sql: &Sql) -> &str {
    sql.only().split_once(" WHERE ").expect("a condition").1
}

/// The name on the right side of an `As` in the graph of a node.
pub fn alias_name(dot: &str) -> &str {
    let (_, name) = dot
        .rsplit_once("<f0>Arel::Nodes::SqlLiteral|<f1>")
        .expect("a literal");
    name.split_once('"').expect("a label").0
}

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

/// The sides of an `OR` / `AND` list, without the parentheses around it.
fn sides<'a>(condition: &'a str, by: &str) -> Vec<&'a str> {
    let bare = condition
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(condition);
    bare.split(by).collect()
}

/// Whether the graph `dot` starts at a node of the Arel class `class`.
fn is_node(dot: &str, class: &str) -> bool {
    dot.contains(&format!("1 [label=\"<f0>Arel::Nodes::{class}\"]"))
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
/// `UnaryOperation.new(:-, operand)`.
fn minus(operand: i64) -> loco_orm::expr::Expr<(), i64, loco_orm::types::Nullable> {
    loco_orm::sql::prefix::<i64, _>("-", val(operand))
}
/// `Grouping.new(expr)`: an operand that needs its parentheses.
fn grouping(expr: &'static str) -> impl Renders {
    User::query().select((raw_expr::<i64>(expr) + 1) * 2)
}
/// `Equality.new(left, right)`.
fn equality(left: &'static str, right: &'static str) -> impl Renders {
    User::filter(raw_expr::<i64>(left).eq(raw_expr::<i64>(right))).select(User::id)
}
/// `Or.new([left, right])`.
fn either(left: &'static str, right: &'static str) -> impl Renders {
    let side = |part| raw::condition(part).cond::<User>();
    User::filter(side(left) | side(right)).select(User::id)
}
/// `InfixOperation.new(:+, a, b)`.
fn plus(a: i64, b: i64) -> impl Renders {
    User::query().select(val(a) + val(b))
}
/// `SelectCore` with sources, projections, two conditions, groups, a window, a having and a comment.
fn select_core(having: &'static str, comment: &'static str) -> impl Renders {
    User::query()
        .filter(raw::condition("g"))
        .filter(raw::condition("h"))
        .window("m", Window::new().order(User::id))
        .annotate(comment)
        .group((User::id, User::name, User::age))
        .having(raw::condition(having))
        .select((User::id, User::name, User::age))
}
/// `SelectStatement` with an offset, a limit, three orders and the `WITH` table `with`.
fn select_statement(with: i64) -> impl Renders {
    let top = Query::<UsersTop>::cte(User::filter(User::karma.gt(with)).select(User::id));
    User::query()
        .with_cte(&top)
        .select(User::id)
        .limit(2)
        .offset(1)
        .order((User::id, User::name, User::age))
}
/// `COUNT(id) OVER (..)`: two orders, a frame, and the partition the caller adds.
fn over(window: Window<User>, preceding: u32) -> impl Renders {
    let window = window
        .order((User::id, User::name))
        .frame(Frame::rows_from(Bound::Preceding(preceding)));
    User::query().select(count_of(User::id).over(window))
}
/// `NamedWindow.new(name)` with two orders, a partition and a frame.
fn named_window(name: &'static str) -> impl Renders {
    let window = Window::new()
        .order((User::id, User::name))
        .partition_by(User::id)
        .frame(Frame::rows_from(Bound::Preceding(3)));
    User::query().window(name, window).select(User::id)
}
fn fragments(parts: &'static [&'static str]) -> impl Renders {
    raw::Fragments::new(parts.iter().map(|part| raw::condition(part)))
}
fn call(name: &'static str) -> impl Renders {
    User::query().select(function(name, [raw_expr::<i64>("zomg")]))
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
        User::query().select(raw_expr::<i64>("foo").as_(Aliases::bar)),
        User::query().select(raw_expr::<i64>("foo").as_(Aliases::bar));
    arel__nodes__as__test_equality_is_not_equal_with_different_ivars, "L37", 2,
        User::query().select(raw_expr::<i64>("foo").as_(Aliases::bar)),
        User::query().select(raw_expr::<i64>("foo").as_(Aliases::baz));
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
        equality("foo", "bar"), equality("foo", "bar");
    arel__nodes__equality__test_is_not_equal_with_different_ivars, "L58", 2,
        equality("foo", "bar"), equality("foo", "baz");
    arel__nodes__infix_operation__test_equality_with_same_ivars, "L33", 1,
        plus(1, 2), plus(1, 2);
    arel__nodes__infix_operation__test_inequality_with_different_ivars, "L38", 2,
        plus(1, 2), plus(1, 3);
    arel__nodes__named_function__test_equality_with_same_ivars, "L19", 1,
        call("omg"), call("omg");
    arel__nodes__named_function__test_inequality_with_different_ivars, "L27", 2,
        call("omg"), call("zomg");
    arel__nodes__grouping__test_equality_is_equal_with_equal_ivars, "L16", 1,
        grouping("foo"), grouping("foo");
    arel__nodes__grouping__test_equality_is_not_equal_with_different_ivars, "L21", 2,
        grouping("foo"), grouping("bar");
    arel__nodes__distinct__test_equality_is_equal_to_other_distinct_nodes, "L11", 1,
        User::query().select(User::id).distinct(), User::query().select(User::id).distinct();
    arel__nodes__distinct__test_equality_is_not_equal_with_other_nodes, "L16", 2,
        User::query().select(User::id).distinct(), User::query().select(User::id);
    arel__nodes__sum__test_equality_is_equal_with_equal_ivars, "L18", 1,
        User::query().select(sum(raw_expr::<i64>("foo"))), User::query().select(sum(raw_expr::<i64>("foo")));
    arel__nodes__sum__test_equality_is_not_equal_with_different_ivars, "L23", 2,
        User::query().select(sum(raw_expr::<i64>("foo"))), User::query().select(sum(raw_expr::<i64>("foo!")));
    arel__nodes__unary_operation__test_equality_with_same_ivars, "L32", 1,
        loco_orm::sql::select(minus(1)), loco_orm::sql::select(minus(1));
    arel__nodes__unary_operation__test_inequality_with_different_ivars, "L37", 2,
        loco_orm::sql::select(minus(1)), loco_orm::sql::select(minus(2));
    arel__nodes__sql_literal__test_equality_is_equal_with_equal_contents, "L44", 1,
        select_raw("foo"), select_raw("foo");
    arel__nodes__sql_literal__test_equality_is_not_equal_with_different_contents, "L49", 2,
        select_raw("foo"), select_raw("bar");
    arel__nodes__or__test_equality_is_equal_with_equal_ivars, "L26", 1,
        either("foo", "bar"), either("foo", "bar");
    arel__nodes__or__test_equality_is_not_equal_with_different_ivars, "L31", 2,
        either("foo", "bar"), either("foo", "baz");
    arel__nodes__true__test_equality_is_equal_to_other_true_nodes, "L11", 1,
        User::filter(Cond::<User>::always()).select(User::id), User::filter(Cond::<User>::always()).select(User::id);
    arel__nodes__true__test_equality_is_not_equal_with_other_nodes, "L16", 2,
        User::filter(Cond::<User>::always()).select(User::id), User::query().select(User::id).distinct();
    arel__nodes__window__test_equality_is_equal_with_equal_ivars, "L19", 1,
        over(Window::new().partition_by(User::id), 3), over(Window::new().partition_by(User::id), 3);
    arel__nodes__window__test_equality_is_not_equal_with_different_ivars, "L32", 2,
        over(Window::new().partition_by(User::id), 3), over(Window::new(), 4);
    arel__nodes__over__test_equality_is_equal_with_equal_ivars, "L58", 1,
        User::query().select(count_of(User::id).over(Window::named("bar"))),
        User::query().select(count_of(User::id).over(Window::named("bar")));
    arel__nodes__over__test_equality_is_not_equal_with_different_ivars, "L66", 2,
        User::query().select(count_of(User::id).over(Window::named("bar"))),
        User::query().select(count_of(User::id).over(Window::named("baz")));
    arel__nodes__bound_sql_literal__test_equality_is_equal_with_equal_components, "L16", 1,
        User::filter(raw::condition("foo + ?").bind(2_i64)).select(User::id),
        User::filter(raw::condition("foo + ?").bind(2_i64)).select(User::id);
    arel__nodes__select_core__test_equality_with_same_ivars, "L50", 1,
        select_core("p", "comment"), select_core("p", "comment");
    arel__nodes__select_statement__test_equality_is_equal_with_equal_ivars, "L31", 1,
        select_statement(1), select_statement(1);
    arel__nodes__select_statement__test_equality_is_not_equal_with_different_ivars, "L48", 2,
        select_statement(1), select_statement(2);
    arel__nodes__not__test_equality_is_equal_with_equal_ivars, "L21", 1,
        User::filter(!User::id.eq(Id::new(1))).select(User::id), User::filter(!User::id.eq(Id::new(1))).select(User::id);
    arel__nodes__not__test_equality_is_not_equal_with_different_ivars, "L26", 2,
        User::filter(!User::id.eq(Id::new(1))).select(User::id), User::filter(!User::id.eq(Id::new(2))).select(User::id);
    arel__nodes__window__test_namedwindow_equality_is_equal_with_equal_ivars, "L49", 1,
        named_window("foo"), named_window("foo");
    arel__nodes__window__test_namedwindow_equality_is_not_equal_with_different_ivars, "L62", 2,
        named_window("foo"), named_window("bar");
    arel__nodes__window__test_currentrow_equality_is_equal_to_other_current_row_nodes, "L71", 1,
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::CurrentRow)))),
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::CurrentRow))));
    arel__nodes__window__test_currentrow_equality_is_not_equal_with_other_nodes, "L76", 2,
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::CurrentRow)))),
        User::query().select(count_of(User::id).over(Window::new().order(User::id).frame(Frame::rows_from(Bound::UnboundedPreceding))));
    arel__nodes__fragments__test_equality_is_equal_with_equal_values, "L12", 1,
        fragments(&["foo", "bar"]), fragments(&["foo", "bar"]);
    arel__nodes__fragments__test_equality_is_not_equal_with_different_values, "L17", 2,
        fragments(&["foo"]), fragments(&["bar"]);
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

/// Two cores that differ in their `HAVING`, then two that differ in their comment.
#[tokio::test]
async fn arel__nodes__select_core__test_inequality_with_different_ivars() {
    let _cx = Cx::arel().await;
    let core = || Sql::of(&select_core("p", "comment"), pg());
    let having = Sql::of(&select_core("l", "comment"), pg());
    check("L71", &distinct(&[core(), having]));
    let comment = Sql::of(&select_core("p", "other"), pg());
    check("L75", &distinct(&[core(), comment]));
}

/// `left.or(right)` / `left.and(right)`: each side keeps the SQL it had (`"users"."id" = 10`, `= 11`).
#[tokio::test]
async fn arel__nodes__equality__test_or_makes_an_or_node() {
    let cx = Cx::arel().await;
    let node = User::id.eq(Id::new(10)) | User::id.eq(Id::new(11));
    let q = User::filter(node).select(User::id);
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    let sides = sides(condition(&sql), " OR ");
    let [left, right] = &sides[..] else {
        panic!("two sides: {sides:?}");
    };
    check_node_sql("L35", &text(*left));
    check_node_sql("L36", &text(*right));
}

#[tokio::test]
async fn arel__nodes__equality__test_and_makes_and_and_node() {
    let cx = Cx::arel().await;
    let node = User::id.eq(Id::new(10)) & User::id.eq(Id::new(11));
    let q = User::filter(node).select(User::id);
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    let sides = sides(condition(&sql), " AND ");
    let [left, right] = &sides[..] else {
        panic!("two sides: {sides:?}");
    };
    check_node_sql("L46", &text(*left));
    check_node_sql("L47", &text(*right));
}

/// `left.or(right)` is a grouping of the two; `node.or(right)` groups again.
#[tokio::test]
async fn arel__nodes__or__test_or_makes_an_or_node() {
    let cx = Cx::arel().await;
    let right = || User::id.eq(Id::new(11));
    let node = || User::id.eq(Id::new(10)) | right();
    let one = User::filter(node()).select(User::id);
    let one = written(&cx, async { one.all().on(cx.db()).await }).await;
    let first = sides(condition(&one), " OR ");
    let [a, b] = &first[..] else {
        panic!("two sides: {first:?}");
    };
    check_node_sql("L14", &text(*a));
    check_node_sql("L15", &text(*b));
    // `(a OR b) OR b` is written as one list: the terms of `node`, then the right side.
    let two = User::filter(node() | right()).select(User::id);
    let two = written(&cx, async { two.all().on(cx.db()).await }).await;
    let second = sides(condition(&two), " OR ");
    let (last, rest) = second.split_last().expect("a list");
    check_node_sql("L18#0", &one);
    check_held("L18#0", &["assert_equal"], rest == first);
    check_node_sql("L19", &text(*last));
}

/// `expr.not` is a `Not` over the expression.
#[tokio::test]
async fn arel__nodes__not__test_not_makes_a_not_node() {
    let cx = Cx::arel().await;
    // A comparison has an opposite and `!` takes it, so no `Not` holds one: the node is asked of a condition
    // that has none.
    let why = "`!` on a comparison writes the opposite operator, which is as true for every row";
    unchecked("L13", &["assert_kind_of"], why);
    unchecked("L14", &["assert_equal"], why);
    let cx = &cx;
    let where_of = |node| async move {
        let q = User::filter(node).select(User::id);
        let sql = written(cx, async { q.all().on(cx.db()).await }).await;
        condition(&sql).to_owned()
    };
    let one = !User::id.eq(Id::new(10));
    assert!(is_node(&one.to_dot(), "NotEqual"));
    assert_eq!(where_of(one).await, r#""users"."id" <> 10"#);
    let either = !(User::id.eq(Id::new(10)) | User::id.eq(Id::new(11)));
    assert!(is_node(&either.to_dot(), "Not"));
    assert_eq!(
        where_of(either).await,
        r#"NOT ("users"."id" = 10 OR "users"."id" = 11)"#
    );
}

/// `InfixOperation.new(:+, 1, 2).as("zomg")`: an `As` over the operation (`1 + 2`).
#[tokio::test]
async fn arel__nodes__infix_operation__test_operation_alias() {
    let cx = Cx::arel().await;
    let aliased = (val(1_i64) + val(2_i64)).as_(Aliases::zomg);
    let dot = aliased.to_dot();
    let q = User::query().select(aliased);
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    let (operation, _) = sql.only().rsplit_once(" AS ").expect("an alias");
    let operation = operation.strip_prefix("SELECT ").expect("a select");
    check_node_sql("L18", &sql);
    check_node_sql("L19", &text(operation));
    check("L20", &alias_name(&dot));
}

/// `operation.desc`: a `Descending` over the operation.
#[tokio::test]
async fn arel__nodes__infix_operation__test_operation_ordering() {
    let cx = Cx::arel().await;
    let q = User::query()
        .select(User::id)
        .order((val(1_i64) + val(2_i64)).desc());
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    let (_, term) = sql.only().split_once(" ORDER BY ").expect("an order");
    let operation = term.strip_suffix(" DESC");
    check_node_sql("L26", &text(term));
    check_node_sql("L27", &text(operation.unwrap_or(term)));
    check_holds("L28", operation.is_some());
}

#[tokio::test]
async fn arel__nodes__unary_operation__test_operation_alias() {
    let cx = Cx::arel().await;
    let aliased = minus(1).as_(Aliases::zomg);
    let dot = aliased.to_dot();
    let q = User::query().select(aliased);
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    let (operation, _) = sql.only().rsplit_once(" AS ").expect("an alias");
    let operation = operation.strip_prefix("SELECT ").expect("a select");
    check_node_sql("L17", &sql);
    check_node_sql("L18", &text(operation));
    check("L19", &alias_name(&dot));
}

#[tokio::test]
async fn arel__nodes__unary_operation__test_operation_ordering() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::id).order(minus(1).desc());
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    let (_, term) = sql.only().split_once(" ORDER BY ").expect("an order");
    let operation = term.strip_suffix(" DESC");
    check_node_sql("L25", &text(term));
    check_node_sql("L26", &text(operation.unwrap_or(term)));
    check_holds("L27", operation.is_some());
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
    let cx = Cx::arel().await;
    let q = User::filter(raw_expr::<String>("'foo'").eq("foo")).select(User::id);
    let sql = written(&cx, async { q.all().on(cx.db()).await }).await;
    check("L10", &condition(&sql));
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
    check_sql("L26", &sql);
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
    let cx = Cx::arel().await;
    let q = User::query().select(val(1_i64) + val(2_i64));
    let t = terms(&written(&cx, async { q.all().on(cx.db()).await }).await);
    check("L10", &Sym::new(&t[1]));
    check("L11", &t[0].parse::<i64>().unwrap());
    check("L12", &t[2].parse::<i64>().unwrap());
}

/// `UnaryOperation.new(:-, 1)`: the operator and its operand.
#[tokio::test]
async fn arel__nodes__unary_operation__test_construct() {
    let _cx = Cx::arel().await;
    let text = loco_orm::sql::select(minus(1)).to_sql_inline(pg()).unwrap();
    let t = terms(&Sql::of(&loco_orm_conformance::sql::SqlText(text), pg()));
    check("L10", &Sym::new(&t[0]));
    check("L11", &t[1].parse::<i64>().unwrap());
}

/// `NamedFunction.new("omg", "zomg")`: the function name and its argument.
#[tokio::test]
async fn arel__nodes__named_function__test_construct() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&call("omg"), pg());
    let text = terms(&sql).join(" ");
    let (name, rest) = text.split_once('(').unwrap();
    check("L10", &name);
    check("L11", &rest.trim_end_matches(')'));
}
