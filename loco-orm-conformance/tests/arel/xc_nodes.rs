//! Unit XC (sprint): `arel/nodes/*` rows whose node compiles to SQL. A node is read as the SQL it
//! renders: the recording (`observed: node_sql`) holds Rails' text for the node an assertion compares.

#![allow(deprecated, reason = "Arel's `extract(\"date\")`")]

use loco_orm::sql::{extract, raw_expr, DatePart};
use loco_orm_conformance::arel::{Named, User, UserClock};
use loco_orm_conformance::oracle::check_node_sql;
use loco_orm_conformance::prelude::*;

use super::xc_nodes2::{alias_name, text};

/// `BindParam.new(value)` as the condition of a statement.
fn bind_param<T: loco_orm::types::SqlType>(value: T) -> Sql {
    let bind = loco_orm::raw::condition("?").bind(value);
    Sql::of(&User::filter(bind).select(User::id), pg())
}

/// Two nodes are equal when they compile to the same text with the same values.
fn same(a: &Sql, b: &Sql) -> bool {
    a.only() == b.only() && format!("{:?}", a.binds) == format!("{:?}", b.binds)
}

/// Rails' `wont_equal`.
fn check_differs(key: &str, a: &Sql, b: &Sql) {
    loco_orm_conformance::oracle::check_held(key, &["refute_equal"], !same(a, b));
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

/// `attr.as(Arel.sql("foo"))`: the attribute is the left side, the alias the right.
#[tokio::test]
async fn arel__nodes__as__test_as_makes_an_as_node() {
    let _cx = Cx::arel().await;
    let node = User::id.raw().as_(Named::foo);
    let dot = node.to_dot();
    let sql = Sql::of(&User::query().select(node), pg());
    let (left, _) = sql.only().rsplit_once(" AS ").expect("an alias");
    check_node_sql(
        "L12",
        &text(left.strip_prefix("SELECT ").expect("a select")),
    );
    check("L13", &alias_name(&dot));
}

/// `attr.as("foo")`: the right side is literal SQL, which the graph of the node names.
#[tokio::test]
async fn arel__nodes__as__test_as_converts_right_to_sqlliteral_if_a_string() {
    let _cx = Cx::arel().await;
    let named = User::id.raw().as_(Named::foo);
    check_holds("L19", alias_name(&named.to_dot()) == "foo");
}

/// `attr.as(:foo)`: a symbol is turned into the same literal.
#[tokio::test]
async fn arel__nodes__as__test_as_converts_right_to_sqlliteral_if_a_symbol() {
    let _cx = Cx::arel().await;
    let named = User::id.raw().as_(Named::foo);
    check_holds("L25", alias_name(&named.to_dot()) == "foo");
}

/// The expression of the only `ORDER BY` term of `text`, without its direction.
fn order_expr(text: &str) -> &str {
    let term = text.rsplit(" ORDER BY ").next().unwrap_or("");
    let term = term.strip_suffix(" DESC").unwrap_or(term);
    term.strip_suffix(" ASC").unwrap_or(term)
}

/// `Ascending.new("zomg").reverse`: a `Descending` over the same expression.
#[tokio::test]
async fn arel__nodes__ascending__test_reverse() {
    let _cx = Cx::arel().await;
    let q = User::query()
        .order(raw_expr::<i64>("zomg").asc())
        .select(User::id)
        .reverse_order();
    let sql = Sql::of(&q, pg());
    check_holds("L16", sql.only().ends_with("zomg DESC"));
    check("L17", &order_expr(sql.only()));
}

/// `Descending.new("zomg").reverse`: an `Ascending` over the same expression.
#[tokio::test]
async fn arel__nodes__descending__test_reverse() {
    let _cx = Cx::arel().await;
    let q = User::query()
        .order(raw_expr::<i64>("zomg").desc())
        .select(User::id)
        .reverse_order();
    let sql = Sql::of(&q, pg());
    check_holds(
        "L16",
        !sql.only().contains("DESC") && sql.only().contains("zomg"),
    );
    check("L17", &order_expr(sql.only()));
}

/// Two bind params of the same value are one node: the same placeholder, the same value.
#[tokio::test]
async fn arel__nodes__bind_param__test_is_equal_to_other_bind_params_with_the_same_value() {
    let _cx = Cx::arel().await;
    check_node_sql("L9", &bind_param(1_i64));
    check_holds("L9#0", same(&bind_param(1_i64), &bind_param(1_i64)));
    let foo = || bind_param("foo".to_owned());
    check_node_sql("L10", &foo());
    check_holds("L10#0", same(&foo(), &foo()));
}

#[tokio::test]
async fn arel__nodes__bind_param__test_is_not_equal_to_other_nodes() {
    let _cx = Cx::arel().await;
    // A value that is stored as NULL is still a parameter; `bind_null` writes the word.
    let none = bind_param(loco_orm::types::Json(None::<i64>));
    check_node_sql("L14", &none);
    let other = User::filter(loco_orm::raw::condition("NULL")).select(User::id);
    check_differs("L14#0", &none, &Sql::of(&other, pg()));
}

#[tokio::test]
async fn arel__nodes__bind_param__test_is_not_equal_to_bind_params_with_different_values() {
    let _cx = Cx::arel().await;
    check_node_sql("L18", &bind_param(1_i64));
    check_differs("L18#0", &bind_param(1_i64), &bind_param(2_i64));
}

/// `table[:timestamp].extract("date")` then `.as("foo")` leaves the extract as it was.
#[tokio::test]
async fn arel__nodes__extract__test_as_should_not_mutate_the_extract() {
    let _cx = Cx::arel().await;
    let field = extract(DatePart::Date, UserClock::timestamp);
    let before = Sql::of(&UserClock::query().select(field.clone()), pg());
    let aliased = Sql::of(
        &UserClock::query().select(field.clone().as_(Named::foo)),
        pg(),
    );
    let after = Sql::of(&UserClock::query().select(field), pg());
    check_node_sql("L26", &after);
    check_holds("L26#0", same(&after, &before) && !same(&after, &aliased));
}

fn distinct(texts: &[String]) -> usize {
    let mut seen: Vec<&String> = Vec::new();
    for t in texts {
        if !seen.contains(&t) {
            seen.push(t);
        }
    }
    seen.len()
}

/// Two extracts of the same part over the same column are one node (`array.uniq.size`).
#[tokio::test]
async fn arel__nodes__extract__test_equality_is_equal_with_equal_ivars() {
    let _cx = Cx::arel().await;
    let (a, b) = (
        UserClock::query().select(extract(DatePart::Date, UserClock::timestamp)),
        UserClock::query().select(extract(DatePart::Date, UserClock::timestamp)),
    );
    assert!(a == b);
    let (a, b) = (Sql::of(&a, pg()), Sql::of(&b, pg()));
    check(
        "L34",
        &distinct(&[a.only().to_owned(), b.only().to_owned()]),
    );
}

#[tokio::test]
async fn arel__nodes__extract__test_equality_is_not_equal_with_different_ivars() {
    let _cx = Cx::arel().await;
    let (a, b) = (
        UserClock::query().select(extract(DatePart::Date, UserClock::timestamp)),
        UserClock::query().select(extract(DatePart::Year, UserClock::timestamp)),
    );
    assert!(a != b);
    let (a, b) = (Sql::of(&a, pg()), Sql::of(&b, pg()));
    check(
        "L40",
        &distinct(&[a.only().to_owned(), b.only().to_owned()]),
    );
}
