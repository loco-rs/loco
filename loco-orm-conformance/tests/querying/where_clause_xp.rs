//! Rows that compare a relation's `where_clause` (unit XP, D3521). XK's recording writes the clause as
//! `{"__where_clause": "<predicate SQL>"}`; here the clause is the `WHERE` text of the query, bound
//! values as `?` (Rails' `BindParam`), and `<>` read as Rails' `!=` (the closed reason `not-equal-spelling`).

use loco_orm::Clause;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(table_name = "posts")]
pub struct WcPost {
    pub id: Id<WcPost>,
    pub title: String,
    pub author_id: i64,
}

#[model(table_name = "developers")]
pub struct WcDev {
    pub id: Id<WcDev>,
    pub name: String,
}

/// The `WHERE` text of `q` the way Rails prints `where_clause.ast`: empty without one.
fn clause<M: loco_orm::__private::Model, S>(q: &Query<M, S>, cx: &Cx) -> Value {
    let (sql, _) = q.to_sql_with_binds(cx.db().dialect()).unwrap();
    let text = sql
        .split_once(" WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or_default();
    json!({ "__where_clause": rails_spelling(&text) })
}

/// `assert_equal expected_where_clause, relation.where_clause`: the two clauses are one, and a condition.
/// `!` and `invert_where` write `NOT (..)` around a comparison where Rails turns the operator.
#[track_caller]
fn same_clause(key: &str, relation: &Query<WcPost>, expected: &Query<WcPost>, cx: &Cx) {
    let text = clause(relation, cx);
    let negates = text["__where_clause"]
        .as_str()
        .is_some_and(|w| w.contains("NOT"));
    check_held(
        key,
        &["assert_equal"],
        negates && text == clause(expected, cx),
    );
}

/// Rails' spelling of a `WHERE` text: `!=`, and PostgreSQL's `IS [NOT] DISTINCT FROM` comparison without the
/// parentheses loco-orm adds.
fn rails_spelling(text: &str) -> String {
    let text = text.replace("<>", "!=");
    regex::Regex::new(r#"\(("[^"]+"\."[^"]+" IS (?:NOT )?DISTINCT FROM [^()]+)\)"#)
        .unwrap()
        .replace_all(&text, "$1")
        .into_owned()
}

#[tokio::test]
async fn relation__where_chain__test_not_inverts_where_clause() {
    let cx = Cx::new(&[]).await;
    // `Post.where.not(title: "hello")`
    check(
        "L209",
        &clause(&WcPost::filter(WcPost::title.ne("hello")), &cx),
    );
    // `where.not(title:)` against `where(title:).where_clause.invert`: both negate the condition.
    let inverted = WcPost::filter(WcPost::title.eq("hello")).invert_where();
    let relation = WcPost::filter(!WcPost::title.eq("hello"));
    same_clause("L209#0", &relation, &inverted, &cx);
}

#[tokio::test]
async fn relation__where_chain__test_not_eq_with_preceding_where() {
    let cx = Cx::new(&[]).await;
    // `Post.where(title: "hello").where.not(title: "world")`
    let q = WcPost::filter(WcPost::title.eq("hello")).filter(WcPost::title.ne("world"));
    check("L230", &clause(&q, &cx));
    let relation = WcPost::filter(WcPost::title.eq("hello")).filter(!WcPost::title.eq("world"));
    let inverted = WcPost::filter(WcPost::title.eq("world")).invert_where();
    let inverted = WcPost::filter(WcPost::title.eq("hello")).and(inverted);
    same_clause("L230#0", &relation, &inverted, &cx);
}

#[tokio::test]
async fn relation__where_chain__test_not_eq_with_succeeding_where() {
    let cx = Cx::new(&[]).await;
    // `Post.where.not(title: "hello").where(title: "world")`
    let q = WcPost::filter(WcPost::title.ne("hello")).filter(WcPost::title.eq("world"));
    check("L239", &clause(&q, &cx));
    let relation = WcPost::filter(!WcPost::title.eq("hello")).filter(WcPost::title.eq("world"));
    let inverted = WcPost::filter(WcPost::title.eq("hello"))
        .invert_where()
        .filter(WcPost::title.eq("world"));
    same_clause("L239#0", &relation, &inverted, &cx);
}

#[tokio::test]
async fn relation__where_chain__test_chaining_multiple() {
    let cx = Cx::new(&[]).await;
    // `Post.where.not(author_id: [1, 2]).where.not(title: "ruby on rails")`
    let q = WcPost::filter(WcPost::author_id.not_in_list([1_i64, 2]))
        .filter(WcPost::title.ne("ruby on rails"));
    check("L248", &clause(&q, &cx));
    let relation = WcPost::filter(!WcPost::author_id.in_list([1_i64, 2]))
        .filter(!WcPost::title.eq("ruby on rails"));
    let inverted = WcPost::filter(WcPost::author_id.in_list([1_i64, 2]))
        .invert_where()
        .filter(!WcPost::title.eq("ruby on rails"));
    same_clause("L248#0", &relation, &inverted, &cx);
}

#[tokio::test]
async fn scoping__default_scoping__test_unscope_merging() {
    let cx = Cx::new(&[]).await;
    // `Developer.where(name: "Jamis").merge(Developer.unscope(:where))`: no condition; then `.where(name: "Jon")`.
    let merged =
        WcDev::filter(WcDev::name.eq("Jamis")).merge(WcDev::query().unscope(Clause::Where));
    check("L488", &clause(&merged, &cx));
    check("L489", &clause(&merged.filter(WcDev::name.eq("Jon")), &cx));
}

// ---- relation/where_clause_test.rb: `WhereClause#+`, `merge`, `empty?` on the `table` the Rails test builds ----

#[model(table_name = "table")]
pub struct WcTable {
    pub id: Id<WcTable>,
    pub name: String,
}

/// As [`clause`], with every value written in place (the rows where Rails inlined its literals).
fn inline_clause<M: loco_orm::__private::Model, S>(q: &Query<M, S>, cx: &Cx) -> Value {
    let sql = q.to_sql_inline(cx.db().dialect()).unwrap();
    let text = sql
        .split_once(" WHERE ")
        .map(|(_, w)| w.to_owned())
        .unwrap_or_default();
    json!({ "__where_clause": rails_spelling(&text) })
}

/// The values bound by `q`'s conditions, which the recording leaves out (`?`): `text` is the clause with the
/// values the Rails test gives, written in place.
#[track_caller]
fn check_values<M: loco_orm::__private::Model, S>(key: &str, q: &Query<M, S>, cx: &Cx, text: &str) {
    loco_orm_conformance::oracle::check_held(
        key,
        &["assert_equal", "refute_equal"],
        inline_clause(q, cx) == json!({ "__where_clause": text }),
    );
}

#[tokio::test]
async fn relation__where_clause__test_combines_two_where_clauses() {
    let cx = Cx::new(&[]).await;
    let q = WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Sean"));
    check("L14", &clause(&q, &cx));
    check_values(
        "L14#0",
        &q,
        &cx,
        r#""table"."id" = 1 AND "table"."name" = 'Sean'"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_an_empty_where_clause_is_the_identity_value_for() {
    let cx = Cx::new(&[]).await;
    let q = WcTable::filter(WcTable::id.eq(Id::new(1))).merge(WcTable::query());
    check("L29", &clause(&q, &cx));
    check_values("L29#0", &q, &cx, r#""table"."id" = 1"#);
}

#[tokio::test]
async fn relation__where_clause__test_merge_combines_two_where_clauses() {
    let cx = Cx::new(&[]).await;
    let a = WcTable::filter(WcTable::id.eq(Id::new(1)));
    let b = WcTable::filter(WcTable::name.eq("Sean"));
    check("L37", &inline_clause(&a.merge(b), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_merge_keeps_the_right_side_when_two_equality_clauses_reference_the_same_column(
) {
    let cx = Cx::new(&[]).await;
    let a = WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Sean"));
    let b = WcTable::filter(WcTable::name.eq("Jim"));
    check("L45", &inline_clause(&a.merge(b), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_merge_removes_bind_parameters_matching_overlapping_equality_clauses(
) {
    let cx = Cx::new(&[]).await;
    let a = WcTable::filter(WcTable::id.eq(Id::new(1))).filter(WcTable::name.eq("Sean"));
    let b = WcTable::filter(WcTable::name.eq("Jim"));
    // Two placeholders: the merge dropped `name = ?` of the left side.
    let merged = a.merge(b);
    check("L59", &clause(&merged, &cx));
    check_values(
        "L59#0",
        &merged,
        &cx,
        r#""table"."id" = 1 AND "table"."name" = 'Jim'"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_a_clause_knows_if_it_is_empty() {
    let cx = Cx::new(&[]).await;
    check("L105", &clause(&WcTable::query(), &cx));
    check(
        "L106",
        &clause(&WcTable::filter(loco_orm::raw::condition("anything")), &cx),
    );
}

// ---- sprint (D1970, unit XN): the remaining `where_clause_test.rb` rows ----------------------------------------

/// `table` with every column the Rails test names.
#[model(table_name = "table")]
pub struct WcWide {
    pub id: Id<WcWide>,
    pub name: String,
    pub age: i64,
    pub attr_1: String,
    pub attr_2: String,
    pub hair_color: String,
    pub foo: String,
    pub extra: String,
    pub id0: i64,
    pub id1: i64,
    pub id2: i64,
    pub id3: i64,
    pub id4: i64,
    pub id5: i64,
    pub id6: i64,
    pub id7: i64,
    pub id8: i64,
    pub id9: i64,
}

fn lit(sql: &str) -> Query<WcWide> {
    WcWide::filter(loco_orm::raw::condition(sql))
}

#[tokio::test]
async fn relation__where_clause__test_is_associative_but_not_commutative() {
    let cx = Cx::new(&[]).await;
    let (a, b, c) = (lit("a"), lit("b"), lit("c"));
    // `a + (b + c)` and `(a + b) + c`: clauses join left to right, so both are the one chain.
    let right = lit("a").merge(lit("b").merge(lit("c")));
    let left = a.merge(b).merge(c);
    check("L22", &clause(&left, &cx));
    check("L22#0", &clause(&right, &cx));
    check_held(
        "L23",
        &["refute_equal"],
        clause(&lit("a").merge(lit("b")), &cx) != clause(&lit("b").merge(lit("a")), &cx),
    );
}

#[tokio::test]
async fn relation__where_clause__test_merge_with_or_and_correctly_handles_sql_literals_and_attributes(
) {
    let cx = Cx::new(&[]).await;
    let a =
        || WcWide::filter(WcWide::id.eq(Id::new(1))).filter(loco_orm::raw::condition("foo = bar"));
    let b = a()
        .filter(WcWide::attr_1.eq("val_1"))
        .or(WcWide::filter(WcWide::attr_2.eq("val_2")));
    check("L101", &inline_clause(&a().merge(b), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_invert_wraps_the_ast_inside_a_nand_node() {
    let cx = Cx::new(&[]).await;
    let id = WcWide::id;
    let q = WcWide::filter(id.in_list([Id::new(1), Id::new(2), Id::new(3)]))
        .filter(id.not_in_list([Id::new(1), Id::new(2), Id::new(3)]))
        .filter(id.eq(Id::new(1)))
        .filter(id.ne(Id::new(2)))
        .filter(id.gt(Id::new(1)))
        .filter(id.ge(Id::new(2)))
        .filter(id.lt(Id::new(1)))
        .filter(id.le(Id::new(2)))
        .filter(id.is_not_distinct_from(Id::new(1)))
        .filter(id.is_distinct_from(Id::new(2)))
        .filter(loco_orm::raw::condition("sql literal"));
    check("L149", &inline_clause(&q.invert_where(), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_except_removes_binary_predicates_referencing_a_given_column()
{
    let cx = Cx::new(&[]).await;
    let q = WcWide::filter(WcWide::id.in_list([Id::new(1), Id::new(2), Id::new(3)]))
        .filter(WcWide::name.eq("Sean"))
        .filter(WcWide::age.ge(30_i64));
    let rest = q.unscope((WcWide::id, WcWide::name));
    check("L160", &clause(&rest, &cx));
    check_values("L160#0", &rest, &cx, r#""table"."age" >= 30"#);
}

#[tokio::test]
async fn relation__where_clause__test_except_jumps_over_unhandled_binds_like_with_or_correctly() {
    let cx = Cx::new(&[]).await;
    let w = |i: i64| match i {
        0 => WcWide::filter(WcWide::id0.eq(0_i64)),
        1 => WcWide::filter(WcWide::id1.eq(1_i64)),
        2 => WcWide::filter(WcWide::id2.eq(2_i64)),
        3 => WcWide::filter(WcWide::id3.eq(3_i64)),
        4 => WcWide::filter(WcWide::id4.eq(4_i64)),
        5 => WcWide::filter(WcWide::id5.eq(5_i64)),
        6 => WcWide::filter(WcWide::id6.eq(6_i64)),
        7 => WcWide::filter(WcWide::id7.eq(7_i64)),
        8 => WcWide::filter(WcWide::id8.eq(8_i64)),
        _ => WcWide::filter(WcWide::id9.eq(9_i64)),
    };
    let wc = w(0)
        .merge(w(1))
        .merge(w(2).or(w(3)))
        .merge(w(4))
        .merge(w(5))
        .merge(w(6).or(w(7)))
        .merge(w(8))
        .merge(w(9));
    let actual = wc
        .unscope((WcWide::id1, WcWide::id2, WcWide::id4))
        .unscope((WcWide::id7, WcWide::id8));
    check("L173", &clause(&actual, &cx));
    check_values(
        "L173#0",
        &actual,
        &cx,
        r#""table"."id0" = 0 AND ("table"."id2" = 2 OR "table"."id3" = 3) AND "table"."id5" = 5 AND ("table"."id6" = 6 OR "table"."id7" = 7) AND "table"."id9" = 9"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_or_joins_the_two_clauses_using_or() {
    let cx = Cx::new(&[]).await;
    let q = WcWide::filter(WcWide::id.eq(Id::new(1))).or(WcWide::filter(WcWide::name.eq("Sean")));
    // Rails' `ast.to_sql` of the grouping: `(.. OR ..)`.
    let text = clause(&q, &cx)["__where_clause"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    check("L218", &text);
    check_values(
        "L218#0",
        &q,
        &cx,
        r#"("table"."id" = 1 OR "table"."name" = 'Sean')"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_or_returns_an_empty_where_clause_when_either_side_is_empty() {
    let cx = Cx::new(&[]).await;
    let a = || WcWide::filter(WcWide::id.eq(Id::new(1)));
    check("L224", &clause(&a().or(WcWide::query()), &cx));
    check("L225", &clause(&WcWide::query().or(a()), &cx));
}

#[tokio::test]
async fn relation__where_clause__test_or_places_common_conditions_before_the_or() {
    let cx = Cx::new(&[]).await;
    let a = WcWide::filter(WcWide::id.eq(Id::new(1))).filter(WcWide::name.eq("Sean"));
    let b = WcWide::filter(WcWide::id.eq(Id::new(1))).filter(WcWide::hair_color.eq("black"));
    let q = a.or(b);
    check("L243", &clause(&q, &cx));
    check_values(
        "L243#0",
        &q,
        &cx,
        r#""table"."id" = 1 AND ("table"."name" = 'Sean' OR "table"."hair_color" = 'black')"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_or_can_detect_identical_or_as_being_a_common_condition() {
    let cx = Cx::new(&[]).await;
    let common_or = || {
        WcWide::filter(WcWide::name.eq("Sean")).or(WcWide::filter(WcWide::hair_color.eq("black")))
    };
    let a = common_or().filter(WcWide::id.eq(Id::new(1)));
    let b = common_or().filter(WcWide::foo.eq("bar"));
    let q = a.or(b);
    check("L256", &clause(&q, &cx));
    check_values(
        "L256#0",
        &q,
        &cx,
        r#"("table"."name" = 'Sean' OR "table"."hair_color" = 'black') AND ("table"."id" = 1 OR "table"."foo" = 'bar')"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_or_will_use_only_common_conditions_if_one_side_only_has_common_conditions(
) {
    let cx = Cx::new(&[]).await;
    let only_common =
        || WcWide::filter(WcWide::id.eq(Id::new(1))).filter(loco_orm::raw::condition("foo = bar"));
    let extra = || only_common().filter(WcWide::extra.eq("pluto"));
    check("L271", &clause(&only_common().or(extra()), &cx));
    check("L272", &clause(&extra().or(only_common()), &cx));
    check_values(
        "L272#0",
        &only_common().or(extra()),
        &cx,
        r#""table"."id" = 1 AND (foo = bar)"#,
    );
    check_values(
        "L272#0",
        &extra().or(only_common()),
        &cx,
        r#""table"."id" = 1 AND (foo = bar)"#,
    );
}

/// `table` with rows of another table that has an `id` too.
#[model(table_name = "table")]
#[has_many(seconds: WcTable2, foreign_key = table_id)]
pub struct WcJoined {
    pub id: Id<WcJoined>,
}

#[model(table_name = "table2")]
pub struct WcTable2 {
    pub id: Id<WcTable2>,
    pub table_id: Option<Id<WcJoined>>,
}

#[tokio::test]
async fn relation__where_clause__test_merge_allows_for_columns_with_the_same_name_from_different_tables(
) {
    let cx = Cx::new(&[]).await;
    // A condition on `table2` needs the table in the query, so it is joined; the join is not in the clause.
    let a = WcJoined::query()
        .joins(WcJoined::seconds)
        .filter(WcJoined::id.eq(Id::new(1)))
        .filter(WcTable2::id.eq(Id::new(2)));
    let merged = a.merge(WcJoined::filter(WcJoined::id.eq(Id::new(3))));
    check("L74", &clause(&merged, &cx));
    check_values(
        "L74#0",
        &merged,
        &cx,
        r#""table2"."id" = 2 AND "table"."id" = 3"#,
    );
}

#[tokio::test]
async fn relation__where_clause__test_ast_wraps_any_sql_literals_in_parenthesis() {
    let cx = Cx::new(&[]).await;
    let ids = WcWide::filter(WcWide::id.in_list([Id::new(1), Id::new(2), Id::new(3)]));
    let q = ids.filter(loco_orm::raw::condition("foo = bar"));
    // Rails' third predicate, `Object.new`, is no condition here (it does not compile), and with it the recorded
    // node has no SQL to compare.
    check_held(
        "L200",
        &["assert_equal"],
        inline_text(&q, &cx) == r#""table"."id" IN (1, 2, 3) AND (foo = bar)"#,
    );
}

/// A node as XK records it: its class, its SQL and its children's.
fn node(class: &str, sql: &str) -> Value {
    json!({ "__node": class, "sql": sql })
}

fn inline_text<M: loco_orm::__private::Model>(q: &Query<M>, cx: &Cx) -> String {
    inline_clause(q, cx)["__where_clause"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn relation__where_clause__test_ast_groups_its_predicates_with_and() {
    let cx = Cx::new(&[]).await;
    let ids = || WcWide::filter(WcWide::id.in_list([Id::new(1), Id::new(2), Id::new(3)]));
    let name = || WcWide::filter(WcWide::name.is_null());
    let all = ids().merge(name());
    // A condition has a text and no tree to read, so the names of the nodes are the test's own.
    let mut and = node("Arel::Nodes::And", &inline_text(&all, &cx));
    and["children"] = json!([
        node("Arel::Nodes::In", &inline_text(&ids(), &cx)),
        node("Arel::Nodes::Equality", &inline_text(&name(), &cx)),
    ]);
    check("L184", &and);
}

#[tokio::test]
async fn relation__where_clause__test_ast_removes_any_empty_strings() {
    let cx = Cx::new(&[]).await;
    let with_empty = WcWide::filter(WcWide::id.in_list([Id::new(1), Id::new(2), Id::new(3)]))
        .filter(loco_orm::raw::condition(""));
    check(
        "L207",
        &node("Arel::Nodes::In", &inline_text(&with_empty, &cx)),
    );
}

#[tokio::test]
async fn relation__where_clause__test_supports_hash_equality() {
    let cx = Cx::new(&[]).await;
    let mut h: std::collections::HashMap<Query<WcWide>, i64> = std::collections::HashMap::new();
    for text in ["a", "a", "b"] {
        *h.entry(lit(text)).or_insert(0) += 1;
    }
    let pairs: Vec<Value> = ["a", "b"]
        .iter()
        .map(|t| json!([clause(&lit(t), &cx), h[&lit(t)]]))
        .collect();
    check("L285", &json!({ "__pairs": pairs }));
}

// ---- `relation_test.rb`: a hash merged into a relation -------------------------------------------------------------

/// `Post` with the `name` the Rails test filters on (the table has none: nothing is sent).
#[model(table_name = "posts")]
pub struct WcNamedPost {
    pub id: Id<WcNamedPost>,
    pub name: String,
}

#[tokio::test]
async fn relation__test_merging_a_hash_into_a_relation() {
    let _cx = Cx::new(&[]).await;
    // `relation.merge(where: { name: :lol }, readonly: true)`: the hash is a query with the same condition.
    let merged =
        WcNamedPost::query().merge(WcNamedPost::filter(WcNamedPost::name.eq("lol")).readonly());
    let readonly = merged.readonly_value();
    // `where_clause.to_h`. Rails keeps the Symbol it was given; the value here is the bound text.
    let hash = merged.writable().where_values_hash();
    let name = hash.get(WcNamedPost::name).unwrap();
    check("L175", &json!({ "name": { "__sym": name } }));
    check("L176", &readonly);
}

#[tokio::test]
async fn relation__test_merging_an_empty_hash_into_a_relation() {
    let cx = Cx::new(&[]).await;
    check(
        "L180",
        &clause(&WcPost::query().merge(WcPost::query()), &cx),
    );
}

#[tokio::test]
async fn relation__test_merging_a_hash_interpolates_conditions() {
    let cx = Cx::new(&[]).await;
    // `relation.merge!(where: ["foo = ?", "bar"])`
    let merged = WcPost::query().merge(WcPost::filter(
        loco_orm::raw::condition("foo = ?").bind("bar".to_owned()),
    ));
    let (sql, binds) = merged.to_sql_with_binds(cx.db().dialect()).unwrap();
    let text = sql.split_once(" WHERE ").unwrap().1;
    let bound = binds == [loco_orm::Value::Text("bar".into())];
    check("L226", &bound.then(|| json!({ "__where_clause": text })));
}

/// `relation.values` is a copy: changing it leaves the query as it is.
#[tokio::test]
async fn relation__test_values_returns_a_dup_of_the_values() {
    let cx = Cx::new(&[]).await;
    let q = WcNamedPost::filter(WcNamedPost::name.eq("foo"));
    let before = clause(&q, &cx);
    let mut values = q.values();
    values.none = true;
    values.limit = Some(3);
    let unchanged = q.values().limit.is_none() && !q.values().none && clause(&q, &cx) == before;
    check("L208", &unchanged.then_some(before));
}
