//! `migration/schema_definitions_test.rb`.
//!
//! Rails' `build_create_table_definition`, `build_create_join_table_definition`,
//! `build_create_index_definition`, `build_change_column_definition` and
//! `build_change_column_default_definition` build a definition object without
//! running it. loco-orm records the same migration calls on a `Schema` without
//! running them, and `Schema::recorded` (D76.1) returns each as a typed
//! `RecordedOp` carrying its `TableSpec` / `IndexSpec` / `ColumnSpec`. Each
//! assertion reads that spec; no database statement is issued for the definition.
//! `test_build_change_column_*` (L81, L93) are Rails-skipped on SQLite.
use loco_orm::migrate::{DefaultValue, RecordedOp, Schema};
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

fn only(s: &Schema) -> RecordedOp {
    let mut ops = s.recorded();
    if ops.len() != 1 {
        panic!("one recorded operation expected, got {}", ops.len());
    }
    ops.remove(0)
}

fn created_table(s: &Schema) -> loco_orm::migrate::TableSpec {
    match only(s) {
        RecordedOp::CreateTable(t) => t,
        other => panic!("expected create_table, got {other:?}"),
    }
}

/// `td.columns.find { |col| col.name == name }.present?`.
fn has_column(t: &loco_orm::migrate::TableSpec, name: &str) -> bool {
    t.columns.iter().any(|c| c.name == name)
}

#[tokio::test]
async fn migration__schema_definitions__test_build_create_table_definition_with_block() {
    let _cx = Cx::new(&[]).await;
    let mut s = Schema::new();
    s.create_table("test", |t| {
        t.id();
        t.string("foo");
    });
    let td = created_table(&s);
    check("L20", &has_column(&td, "id"));
    check("L23", &has_column(&td, "foo"));
}

#[tokio::test]
async fn migration__schema_definitions__test_build_create_table_definition_without_block() {
    let _cx = Cx::new(&[]).await;
    let mut s = Schema::new();
    s.create_table("test", |t| {
        t.id();
    });
    check("L30", &has_column(&created_table(&s), "id"));
}

/// A join table `comments_posts` of `posts` and `comments` over a scratch database
/// that has both tables (the `table_exists?` guards, L34 and L35).
async fn posts_and_comments() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("posts", |t| {
            t.id();
        });
        s.create_table("comments", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

fn join_names(s: &Schema) -> (String, Vec<String>) {
    match only(s) {
        RecordedOp::CreateJoinTable(j) => {
            let mut cols: Vec<String> = j.table.columns.iter().map(|c| c.name.clone()).collect();
            cols.sort();
            (j.table.name, cols)
        }
        other => panic!("expected create_join_table, got {other:?}"),
    }
}

#[tokio::test]
async fn migration__schema_definitions__test_build_create_join_table_definition_with_block() {
    let mut m = posts_and_comments().await;
    check("L34", &m.catalog().table_exists("posts").await);
    check("L35", &m.catalog().table_exists("comments").await);
    let mut s = Schema::new();
    s.create_join_table("posts", "comments", |t| {
        t.string("another_col");
    });
    let (name, cols) = join_names(&s);
    check("L41", &Sym::new(&name));
    check("L42", &cols);
}

#[tokio::test]
async fn migration__schema_definitions__test_build_create_join_table_definition_without_block() {
    let mut m = posts_and_comments().await;
    check("L46", &m.catalog().table_exists("posts").await);
    check("L47", &m.catalog().table_exists("comments").await);
    let mut s = Schema::new();
    s.create_join_table("posts", "comments", |_| {});
    let (name, cols) = join_names(&s);
    check("L51", &Sym::new(&name));
    check("L52", &cols);
}

#[tokio::test]
async fn migration__schema_definitions__test_build_create_index_definition() {
    let _cx = Cx::new(&[]).await;
    let mut s = Schema::new();
    s.add_index("test", "foo");
    match only(&s) {
        RecordedOp::AddIndex(i) => check("L61", &i.name),
        other => panic!("expected add_index, got {other:?}"),
    }
}

#[tokio::test]
async fn migration__schema_definitions__test_build_change_column_definition() {
    // `unless current_adapter?(:SQLite3Adapter)`.
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut s = Schema::new();
    s.change_column("test", "foo", |c| {
        c.integer();
    });
    match only(&s) {
        RecordedOp::ChangeColumn { column, .. } => check("L88", &column.name),
        other => panic!("expected change_column, got {other:?}"),
    }
}

#[tokio::test]
async fn migration__schema_definitions__test_build_change_column_default_definition() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("test", |t| {
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let change =
        |s: &mut Schema| s.change_column_default("test", "foo", DefaultValue::none(), "new");
    let mut s = Schema::new();
    change(&mut s);
    let RecordedOp::ChangeDefault { column, .. } = only(&s) else {
        panic!("expected change_default");
    };
    check("L102", &column);
    // A recorded default does not show its value, so it is read from the column that got it.
    m.apply(change)
        .await
        .unwrap_or_else(|e| panic!("change_column_default: {e}"));
    let changed = m.db().schema().column("test", "foo").await;
    let changed = changed.unwrap_or_else(|e| panic!("column: {e}"));
    check(
        "L99",
        &changed.and_then(|c| c.default_text().map(str::to_owned)),
    );
}
