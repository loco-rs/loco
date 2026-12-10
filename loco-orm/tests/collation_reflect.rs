//! D659: column collation, reflected and changed (Rails `adapters/{postgresql,sqlite3}/
//! collation_test.rb`): a string/text column keeps its collation across `create_table`,
//! `add_column` and `change_column`, and `connection.columns` reports it. SQLite always,
//! Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::{two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Collation, Migrator};
use loco_orm::{Db, Dialect, Reflect};

fn named(n: &str) -> Collation {
    Collation::Named(n.into())
}

async fn collation_of(db: &Db, column: &str) -> Option<String> {
    db.schema()
        .columns("collations")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == column)
        .unwrap_or_else(|| panic!("no column {column}"))
        .collation
}

async fn run(db: &Db, base: fn(&mut Schema), op: fn(&mut Schema)) {
    Migrator::new(db, two(F(base), F(op))).up().await.unwrap();
}

fn base_sqlite(s: &mut Schema) {
    s.create_table("collations", |t| {
        t.id();
        t.string("string_nocase").collation(named("NOCASE")).null();
        t.text("text_rtrim").collation(named("RTRIM")).null();
        // The decimal column's comma must not confuse the collation parse.
        t.decimal("decimal_col", 6, 2).null();
        t.string("string_after_decimal_nocase")
            .collation(named("NOCASE"))
            .null();
        t.string("plain").null();
    });
}

fn base_pg(s: &mut Schema) {
    s.create_table("collations", |t| {
        t.id();
        t.string("string_c").collation(named("C")).null();
        t.text("text_posix").collation(named("POSIX")).null();
        t.string("plain").null();
    });
}

fn add_sqlite(s: &mut Schema) {
    s.add_column("collations", "title", |c| {
        c.string().collation(named("RTRIM")).null();
    });
    s.add_column("collations", "description", |c| {
        c.string().null();
    });
    s.change_column("collations", "description", |c| {
        c.text().collation(named("RTRIM")).null();
    });
}

fn add_pg(s: &mut Schema) {
    s.add_column("collations", "title", |c| {
        c.string().collation(named("C")).null();
    });
    s.add_column("collations", "description", |c| {
        c.string().null();
    });
    s.change_column("collations", "description", |c| {
        c.text().collation(named("POSIX")).null();
    });
}

#[tokio::test]
async fn sqlite_columns_report_their_collation() {
    let db = common::sqlite().await;
    run(&db, base_sqlite, add_sqlite).await;
    assert_eq!(
        collation_of(&db, "string_nocase").await.as_deref(),
        Some("NOCASE")
    );
    assert_eq!(
        collation_of(&db, "text_rtrim").await.as_deref(),
        Some("RTRIM")
    );
    // A column behind the decimal one is still found.
    assert_eq!(
        collation_of(&db, "string_after_decimal_nocase")
            .await
            .as_deref(),
        Some("NOCASE")
    );
    assert_eq!(collation_of(&db, "decimal_col").await, None);
    assert_eq!(collation_of(&db, "plain").await, None);
    // add_column, then change_column string -> text.
    assert_eq!(collation_of(&db, "title").await.as_deref(), Some("RTRIM"));
    assert_eq!(
        collation_of(&db, "description").await.as_deref(),
        Some("RTRIM")
    );
    let d = db
        .schema()
        .columns("collations")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "description")
        .unwrap();
    assert!(d.sql_type.eq_ignore_ascii_case("text"), "{}", d.sql_type);
}

#[tokio::test]
async fn postgres_columns_report_their_collation() {
    let Some(db) = common::pg("collation_reflect").await else {
        return;
    };
    assert_eq!(db.dialect(), Dialect::Postgres);
    run(&db, base_pg, add_pg).await;
    assert_eq!(collation_of(&db, "string_c").await.as_deref(), Some("C"));
    assert_eq!(
        collation_of(&db, "text_posix").await.as_deref(),
        Some("POSIX")
    );
    assert_eq!(collation_of(&db, "plain").await, None);
    assert_eq!(collation_of(&db, "title").await.as_deref(), Some("C"));
    assert_eq!(
        collation_of(&db, "description").await.as_deref(),
        Some("POSIX")
    );
    let d = db
        .schema()
        .columns("collations")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "description")
        .unwrap();
    assert_eq!(d.sql_type, "text");
}
