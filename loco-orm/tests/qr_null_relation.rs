//! `null_relation_test.rb` metadata rows (unit QR, D1051): `none` renders `WHERE (1=0)` and
//! `where_values_hash` reports the pinned columns.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use loco_orm::prelude::*;
use loco_orm::Dialect;

#[model(table = "qr_devs")]
pub struct Dev {
    pub id: Id<Dev>,
    pub salary: i64,
    pub name: String,
}

#[test]
fn null_relation__test_null_relation_metadata_methods() {
    let sql = Dev::none().to_sql(Dialect::Sqlite).unwrap();
    assert!(sql.contains(" WHERE (1=0)"), "{sql}");
    assert!(Dev::none().where_values_hash().is_empty());
}

#[test]
fn null_relation__test_null_relation_where_values_hash() {
    let h = Dev::none()
        .filter(Dev::salary.eq(100_000))
        .where_values_hash();
    assert_eq!(h.len(), 1);
    assert_eq!(h.get(Dev::salary), Some(100_000));
    assert!(!h.has(Dev::name));
}

// D1052: Rails `merge(where: .., readonly: ..)` is typed as `merge(Query)`; the hash's keys are
// the query's own methods, so an unknown key cannot be written at all.
#[test]
fn relation__test_merging_a_hash_into_a_relation() {
    let merged = Dev::query().merge(Dev::filter(Dev::name.eq("lol")));
    let sql = merged.to_sql(Dialect::Sqlite).unwrap();
    assert!(sql.contains("name"), "{sql}");
    let h = merged.where_values_hash();
    assert_eq!(h.get(Dev::name).as_deref(), Some("lol"));
}

#[test]
fn relation__predicate_builder__test_does_not_mutate() {
    let defaults = Dev::name.eq("rails") & Dev::salary.eq(1);
    let first = Dev::filter(defaults.clone())
        .to_sql(Dialect::Sqlite)
        .unwrap();
    let second = Dev::filter(defaults).to_sql(Dialect::Sqlite).unwrap();
    assert_eq!(first, second);
}
