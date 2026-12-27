//! `adapters/sqlite3/virtual_table_test.rb` (`virtual-tables`): an FTS5 table dumped as
//! `create_virtual_table`, loaded back, and the `CREATE VIRTUAL TABLE` text read.
use loco_orm::migrate::DumpOptions;
use loco_orm::reflect::{DbVirtualTable, Reflect};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `setup`: `create_virtual_table :searchables, :fts5, ["content", "meta UNINDEXED", "tokenize='porter ascii'"]`.
async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_virtual_table(
            "searchables",
            "fts5",
            ["content", "meta UNINDEXED", "tokenize='porter ascii'"],
        );
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

async fn dump(m: &Mig, options: DumpOptions) -> String {
    m.db()
        .dump_schema(&options)
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn adapters__sqlite3__virtual_table__test_schema_dump() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let out = dump(&m, DumpOptions::new()).await;
    check_match("L21", &out, "searchables_docsize");
    check_match(
        "L22",
        &out,
        r#"s\.create_virtual_table\("searchables", "fts5", \["content", "meta UNINDEXED", "tokenize='porter ascii'"\]\);"#,
    );
}

#[tokio::test]
async fn adapters__sqlite3__virtual_table__test_schema_dump_ignores_virtual_tables_in_ignore_tables(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let out = dump(&m, DumpOptions::new().ignore("searchables")).await;
    check_match("L28", &out, r#"create_virtual_table\("searchables""#);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_table__test_schema_load() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `ActiveRecord::Schema.define { create_virtual_table :emails, :fts5, ["content", "meta UNINDEXED"] }`
    m.apply(|s| {
        s.create_virtual_table("emails", "fts5", ["content", "meta UNINDEXED"]);
    })
    .await
    .unwrap_or_else(|e| panic!("define: {e}"));
    let exists = m
        .db()
        .schema()
        .virtual_tables()
        .await
        .unwrap_or_else(|e| panic!("virtual_tables: {e}"))
        .iter()
        .any(|t| t.name == "emails");
    check("L38", &exists);
}

#[tokio::test]
async fn adapters__sqlite3__virtual_table__test_virtual_table_regex_matches_empty_parentheses() {
    if rails_skipped() {
        return;
    }
    let _m = Mig::new().await;
    let table = DbVirtualTable::parse("foo", "CREATE VIRTUAL TABLE foo USING bar()");
    check_held("L47", &["refute_nil"], table.is_some());
    check("L48", &table.as_ref().map(|t| t.module.clone()));
    check("L49", &table.map(|t| t.values.join(", ")));
}
