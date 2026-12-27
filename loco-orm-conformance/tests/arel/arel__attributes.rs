//! `arel/attributes_test.rb` (D3539): the `lower` method of an attribute, and node equality as
//! the compiled SQL of the nodes (`array.uniq.size` counts the distinct statements).

use loco_orm::raw::quoting::{quote_column_name, quote_table_name};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::SqlText;

/// `Attribute.new(relation, name)` as it compiles: `"relation"."name"`.
fn attribute(relation: &str, name: &str) -> SqlText {
    SqlText(format!(
        "{}.{}",
        quote_table_name(relation),
        quote_column_name(name)
    ))
}

#[tokio::test]
async fn arel__attributes__test_responds_to_lower() {
    let cx = Cx::arel().await;
    // `Table.new(:users)[:foo].lower`: a `LOWER` function node over the attribute.
    let foo = attribute("users", "foo");
    let q = loco_orm::sql::select(loco_orm::sql::lower(loco_orm::sql::raw_expr::<String>(
        &foo.0,
    )));
    let sql = Sql::of(&q, cx.db().dialect());
    let text = sql.statements[0].clone();
    // `node.name`: what is written before the opening parenthesis.
    let name = text
        .trim_start_matches("SELECT ")
        .split('(')
        .next()
        .unwrap_or_default()
        .to_owned();
    check("L11", &name);
    // `node.expressions`: the attribute it wraps, as it stands between the parentheses.
    let (_, wrapped) = text.split_once('(').unwrap();
    let (wrapped, _) = wrapped.rsplit_once(')').unwrap();
    check_subject_sql(1, &Sql::of(&SqlText(wrapped.to_owned()), cx.db().dialect()));
}

/// The number of distinct statements among `nodes` (Ruby `array.uniq.size`).
fn uniq_size(cx: &Cx, nodes: &[SqlText]) -> usize {
    nodes
        .iter()
        .map(|n| Sql::of(n, cx.db().dialect()).statements[0].clone())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

#[tokio::test]
async fn arel__attributes__test_equality_is_equal_with_equal_ivars() {
    let cx = Cx::arel().await;
    // `[Attribute.new("foo", "bar"), Attribute.new("foo", "bar")].uniq.size`
    let n = uniq_size(&cx, &[attribute("foo", "bar"), attribute("foo", "bar")]);
    check("L18", &n);
}

#[tokio::test]
async fn arel__attributes__test_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // `[Attribute.new("foo", "bar"), Attribute.new("foo", "baz")].uniq.size`
    let n = uniq_size(&cx, &[attribute("foo", "bar"), attribute("foo", "baz")]);
    check("L23", &n);
}
