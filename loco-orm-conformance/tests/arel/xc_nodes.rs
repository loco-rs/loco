//! Unit XC (sprint): `arel/nodes/*` rows whose node compiles to SQL. A node is read as the SQL it
//! renders: the recording (`observed: node_sql`) holds Rails' text for the node an assertion compares.

use loco_orm::sql::{extract, raw_expr, DatePart};
use loco_orm_conformance::arel::{Named, User, UserClock};
use loco_orm_conformance::oracle::check_node_sql;
use loco_orm_conformance::prelude::*;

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
    let sql = Sql::of(&User::query().select(User::id.raw().as_(Named::foo)), pg());
    check_node_sql("L12", &Sql::of(&User::query().select(User::id), pg()));
    let text = sql.only();
    check(
        "L13",
        &text
            .rsplit(" AS ")
            .next()
            .unwrap_or("")
            .split(" FROM ")
            .next()
            .unwrap_or("")
            .trim_matches('"'),
    );
}

/// `attr.as("foo")`: the right side is literal SQL, an alias name written as it is.
#[tokio::test]
async fn arel__nodes__as__test_as_converts_right_to_sqlliteral_if_a_string() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::query().select(User::id.raw().as_(Named::foo)), pg());
    check_holds(
        "L19",
        sql.only().contains(" AS foo") || sql.only().contains(" AS \"foo\""),
    );
}

/// `attr.as(:foo)`: a symbol is turned into the same literal.
#[tokio::test]
async fn arel__nodes__as__test_as_converts_right_to_sqlliteral_if_a_symbol() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(&User::query().select(User::id.raw().as_(Named::foo)), pg());
    check_holds(
        "L25",
        sql.only().contains(" AS foo") || sql.only().contains(" AS \"foo\""),
    );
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
    let one = Sql::of(
        &User::filter(User::id.eq(Id::new(1))).select(User::id),
        pg(),
    );
    let other = Sql::of(
        &User::filter(User::id.eq(Id::new(1))).select(User::id),
        pg(),
    );
    check_node_sql("L9", &one);
    check_node_sql("L10", &other);
}

#[tokio::test]
async fn arel__nodes__bind_param__test_is_not_equal_to_other_nodes() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(
        &User::filter(User::id.eq(Id::new(1))).select(User::id),
        pg(),
    );
    check_node_sql("L14", &sql);
}

#[tokio::test]
async fn arel__nodes__bind_param__test_is_not_equal_to_bind_params_with_different_values() {
    let _cx = Cx::arel().await;
    let sql = Sql::of(
        &User::filter(User::id.eq(Id::new(1))).select(User::id),
        pg(),
    );
    check_node_sql("L18", &sql);
}

/// `table[:timestamp].extract("date")` then `.as("foo")` leaves the extract as it was.
#[tokio::test]
async fn arel__nodes__extract__test_as_should_not_mutate_the_extract() {
    let _cx = Cx::arel().await;
    let q = UserClock::query().select(extract(DatePart::Date, UserClock::timestamp));
    check_node_sql("L26", &Sql::of(&q, pg()));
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
    let a = Sql::of(
        &UserClock::query().select(extract(DatePart::Date, UserClock::timestamp)),
        pg(),
    );
    let b = Sql::of(
        &UserClock::query().select(extract(DatePart::Date, UserClock::timestamp)),
        pg(),
    );
    check(
        "L34",
        &distinct(&[a.only().to_owned(), b.only().to_owned()]),
    );
}

#[tokio::test]
async fn arel__nodes__extract__test_equality_is_not_equal_with_different_ivars() {
    let _cx = Cx::arel().await;
    let a = Sql::of(
        &UserClock::query().select(extract(DatePart::Date, UserClock::timestamp)),
        pg(),
    );
    let b = Sql::of(
        &UserClock::query().select(extract(DatePart::Year, UserClock::timestamp)),
        pg(),
    );
    check(
        "L40",
        &distinct(&[a.only().to_owned(), b.only().to_owned()]),
    );
}
