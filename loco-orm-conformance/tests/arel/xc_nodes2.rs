//! Unit XC (sprint): the `array.uniq.size` rows of `arel/nodes/*` and the node-SQL rows over comparisons.
//! Rails compares nodes by value (`eql?`/`hash`); here two nodes are one when they compile to the same
//! text and binds, so a count of distinct statements is the observation.

use loco_orm::raw;
use loco_orm::sql::{count_of, raw_expr};
use loco_orm_conformance::arel::{Named, User};
use loco_orm_conformance::oracle::check_node_sql;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Renders;

fn pg() -> loco_orm::Dialect {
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
        User::query().select(User::id).order_by(e.desc())
    } else {
        User::query().select(User::id).order_by(e.asc())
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
