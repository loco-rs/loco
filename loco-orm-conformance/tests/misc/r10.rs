//! Unit AR (D575): rows once ruled n/a(R10) "runtime schema reflection" that have a typed form.
//!
//! The model's column list is a compile-time constant (`Model::COLUMNS`, `Model::ATTRIBUTES`,
//! `#[model(ignored_columns = [..])]`); what the *database* has is `db.schema()`. Rails'
//! `columns_hash` / `column_names` / `ignored_columns` rows compare those two.
#![allow(unused_imports)]
use loco_orm::model::Model;
use loco_orm::prelude::*;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::ar::assoc::bm_a::{BmDeveloper, NonExistentTable};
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
    // A model that ignores `name` has no `name` column. What Rails' test is named after is not checked: the columns are
    // part of the declaration, so nothing is cached before it that ignoring a column would have to drop.
    check_match("L1886", &model_columns::<R10Developer>(), "^name$");
}

#[tokio::test]
async fn base__test_attribute_names_on_table_not_exists() {
    let cx = Cx::new(&[]).await;
    // `NonExistentTable.attribute_names` is `[]`: Rails asks the table. A model here names its attributes itself, table
    // or no table, so `NonExistentTable::ATTRIBUTES` is not empty and that is not checked. What is: the database has
    // none of them, and reading the columns of the table is an error.
    let schema = cx.db().schema();
    let mut names: Vec<&str> = Vec::new();
    for name in NonExistentTable::ATTRIBUTES {
        if schema
            .column_exists(NonExistentTable::TABLE, name)
            .await
            .unwrap()
        {
            names.push(name);
        }
    }
    // Reading the columns of the missing table is an error, not an empty list.
    let columns = schema.columns_of::<NonExistentTable>().await;
    if !matches!(columns, Err(loco_orm::Error::Database(_))) {
        names.push("columns were read");
    }
    check("L1643", &names);
}
