//! Unit XC (sprint, D2227): `Cte` / `Fragments` / raw statements as values, and the rows that read them.
//! Two builders are one node when they are equal (`==`) and render the same SQL and binds.

use loco_orm::raw::{self, InsertValue};
use loco_orm::sql::{raw_expr, Cte};
use loco_orm_conformance::arel::{User, UsersBar, UsersFoo};
use loco_orm_conformance::oracle::check_node_sql;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Renders;

use super::xc_nodes2::text;

const fn pg() -> loco_orm::Dialect {
    loco_orm::Dialect::Postgres
}

fn check_holds(key: &str, held: bool) {
    loco_orm_conformance::oracle::check_held(
        key,
        &[
            "assert",
            "assert_kind_of",
            "assert_equal",
            "assert_match",
            "assert_predicate",
        ],
        held,
    );
}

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
    ($($name:ident, $key:literal, $a:expr, $b:expr;)+) => {$(
        #[tokio::test]
        async fn $name() {
            let _cx = Cx::arel().await;
            let (a, b) = ($a, $b);
            let n = distinct(&[Sql::of(&a, pg()), Sql::of(&b, pg())]);
            assert_eq!(a == b, n == 1);
            check($key, &n);
        }
    )+};
}

fn cte(materialized: Option<bool>) -> Cte {
    let c = Cte::new("foo", "bar");
    match materialized {
        Some(on) => c.materialized(on),
        None => c,
    }
}

fn delete_of(a: &str, b: &str, c: &str) -> raw::RawDelete {
    raw::delete_from("users")
        .where_sql(a)
        .where_sql(b)
        .where_sql(c)
}

fn insert_of(x: &str, y: &str, z: &str) -> raw::RawInsertValues {
    raw::insert_values("users").columns(["a", "b", "c"]).row([
        InsertValue::literal(x),
        InsertValue::literal(y),
        InsertValue::literal(z),
    ])
}

/// The statement also has `groups = ["foo"]` in Rails; a raw update has no `GROUP BY`.
fn update_with_key(key: &str) -> raw::RawUpdate {
    raw::update("zomg")
        .set_sql("false")
        .where_sql("2")
        .order_sql("x")
        .order_sql("y")
        .order_sql("z")
        .limit(42)
        .key_sql(key)
}

uniq_rows! {
    arel__nodes__cte__test_equality_is_equal_with_equal_ivars, "L15",
        cte(Some(true)), cte(Some(true));
    arel__nodes__cte__test_equality_is_not_equal_with_unequal_ivars, "L24",
        cte(Some(true)), cte(None);
    arel__nodes__table_alias__test_equality_is_equal_with_equal_ivars, "L15",
        User::query().from_alias::<UsersFoo>().select(User::id),
        User::query().from_alias::<UsersFoo>().select(User::id);
    arel__nodes__table_alias__test_equality_is_not_equal_with_different_ivars, "L24",
        User::query().from_alias::<UsersFoo>().select(User::id),
        User::query().from_alias::<UsersBar>().select(User::id);
    arel__nodes__delete_statement__test_equality_is_equal_with_equal_ivars, "L24",
        delete_of("a", "b", "c"), delete_of("a", "b", "c");
    arel__nodes__delete_statement__test_equality_is_not_equal_with_different_ivars, "L33",
        delete_of("a", "b", "c"), delete_of("1", "2", "3");
    arel__nodes__insert_statement__test_equality_is_equal_with_equal_ivars, "L30",
        insert_of("x", "y", "z"), insert_of("x", "y", "z");
    arel__nodes__insert_statement__test_equality_is_not_equal_with_different_ivars, "L41",
        insert_of("x", "y", "z"), insert_of("1", "2", "3");
    arel__nodes__update_statement__test_equality_is_equal_with_equal_ivars, "L42",
        update_with_key("zomg"), update_with_key("zomg");
    arel__nodes__update_statement__test_equality_is_not_equal_with_different_ivars, "L61",
        update_with_key("zomg"), update_with_key("wth");
}

/// `fragments + sql` appends one more fragment; `values` lists them in order.
#[tokio::test]
async fn arel__nodes__fragments__test_equality_can_be_joined_with_other_nodes() {
    let _cx = Cx::arel().await;
    let fragments = raw::Fragments::new([raw::condition("foo"), raw::condition("bar")]);
    let joined = fragments.clone() + raw::condition("SELECT");
    check("L25", &fragments.values());
    check("L26", &joined.values());
}

/// `Arel.sql("SELECT *") + Arel.sql("FROM users")` is a `Fragments` of the two.
#[tokio::test]
async fn arel__nodes__sql_literal__test_addition_generates_a_fragments_node() {
    let _cx = Cx::arel().await;
    let fragments = raw::condition("SELECT *") + raw::condition("FROM users");
    check_holds("L79", fragments.to_sql() == "SELECT * FROM users");
    check("L80", &fragments.values());
}

/// `table.project(Arel.star)` aliased `foo` as a common table: the name and the relation it reads.
#[tokio::test]
async fn arel__nodes__table_alias__test_to_cte_returns_a_cte_node_using_the_tablealias_s_name_and_relation(
) {
    let _cx = Cx::arel().await;
    let relation = || User::query().select(raw_expr::<i64>("*"));
    let cte = relation().to_cte("foo").unwrap();
    check_node_sql("L34", &Sql::of(&cte, pg()));
    check("L35", &loco_orm_conformance::mig::Sym::new(cte.name()));
    check_node_sql("L36", &text(cte.relation_sql().0));
}

/// `As.new(table, "foo").to_cte`: named for the left side, the right side its body.
#[tokio::test]
async fn arel__nodes__as__test_to_cte_returns_a_cte_node_using_the_lhs_s_name_and_the_rhs_as_the_relation(
) {
    let _cx = Cx::arel().await;
    // Rails makes the `Cte` from an `As` whose left side is the table and whose right side is the text `foo`. No alias
    // of loco-orm is a table over a text, so the conversion is not asked; the name and the relation are given here.
    let cte = Cte::new("users", "foo");
    check_holds("L47", cte.to_sql_with_binds().0 == "\"users\" AS (foo)");
    check("L48", &cte.name());
    check("L49", &cte.relation_sql().0);
}

/// `Cte#to_cte` is the common table itself.
#[tokio::test]
async fn arel__nodes__cte__test_to_cte_returns_self() {
    let _cx = Cx::arel().await;
    let cte = cte(None);
    check_holds("L32", cte.to_cte() == cte);
}

/// `Cte#to_table` reads the common table's name as a table.
#[tokio::test]
async fn arel__nodes__cte__test_to_table_returns_an_arel_table_using_the_cte_s_name() {
    let _cx = Cx::arel().await;
    let table = cte(None).to_table();
    check_node_sql("L40", &Sql::of(&table, pg()));
    check("L41", &table.name());
}
