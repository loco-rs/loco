//! Unit AR (D575): rows once ruled n/a(R10) "runtime schema reflection" that have a typed form.
//!
//! The model's column list is a compile-time constant (`Model::COLUMNS`, `Model::ATTRIBUTES`,
//! `#[model(ignored_columns = [..])]`); what the *database* has is `db.schema()`. Rails'
//! `columns_hash` / `column_names` / `ignored_columns` rows compare those two.
#![allow(unused_imports)]
use loco_orm::model::Model;
use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::bm_a::{BmDeveloper, NonExistentTable};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

use super::base_attribute_methods::{IgnoringDeveloper, SubDeveloper, SymbolIgnoredDeveloper};

/// `Developer` with `ignored_columns = [:name]` only (`base_test.rb:1885`).
#[model(table_name = "developers", ignored_columns = ["name"])]
pub struct R10Developer {
    pub id: Id<R10Developer>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}

/// The names of the columns the model declares, one per line.
fn model_columns<M: Model>() -> String {
    M::COLUMNS
        .iter()
        .map(|c| c.name)
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn base__test_ignored_columns_are_not_present_in_columns_hash() {
    let cx = Cx::new(&["developers"]).await;
    // `Developer.reset_column_information; assert_includes Developer.columns_hash, "first_name"`:
    // the table has the column.
    let table: Vec<String> = cx
        .db()
        .schema()
        .columns("developers")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    check_match("L1798", &table.join("\n"), "^first_name$");
    // `Developer`, `SubDeveloper` and `SymbolIgnoredDeveloper`, each a model that ignores the column.
    for (line, columns) in [
        ("L1799", model_columns::<IgnoringDeveloper>()),
        ("L1800", model_columns::<SubDeveloper>()),
        ("L1801", model_columns::<SymbolIgnoredDeveloper>()),
    ] {
        check_match(line, &columns, "^first_name$");
    }
}

#[tokio::test]
async fn base__test_ignored_columns_are_stored_as_an_array_of_string() {
    let _cx = Cx::new(&[]).await;
    // `Developer.ignored_columns = [:first_name, :last_name]` reads back as strings.
    check(
        "L1862",
        &<BmDeveloper as Model>::IGNORED_COLUMN_NAMES.to_vec(),
    );
    check(
        "L1863",
        &<SymbolIgnoredDeveloper as Model>::IGNORED_COLUMN_NAMES.to_vec(),
    );
}

#[tokio::test]
async fn base__test_when_assigning_new_ignored_columns_it_invalidates_cache_for_column_names() {
    let _cx = Cx::new(&[]).await;
    // A model that ignores `name` has no `name` column. The columns are part of the declaration: that a list changed
    // later, once the names were read, drops the names kept is the known gap.
    check_match("L1886", &model_columns::<R10Developer>(), "^name$");
    let _ = known_gap(OracleDialect::current(), "ignored-columns-at-run-time");
}

#[tokio::test]
async fn base__test_attribute_names_on_table_not_exists() {
    let cx = Cx::new(&[]).await;
    // `NonExistentTable.attribute_names` is `[]`: Rails asks the table. A model here names its attributes itself, table
    // or no table, so `NonExistentTable::ATTRIBUTES` is not empty. Asking the database is an error, not an empty list.
    let columns = cx.db().schema().columns_of::<NonExistentTable>().await;
    assert!(matches!(columns, Err(loco_orm::Error::Database(_))));
    let _ = known_gap(OracleDialect::current(), "attribute-names-of-missing-table");
}
