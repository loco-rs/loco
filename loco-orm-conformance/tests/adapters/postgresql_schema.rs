//! `adapters/postgresql/schema_test.rb` (`SchemaTest`): schema DDL (`pg-schema-ddl`) and the
//! rows that name a schema in a table (`pg-schema-qualified`). The schemas live in the shared
//! database, so every test drops the ones it uses first and last (Rails' `teardown`).
use std::sync::{Arc, Mutex};

use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_holds, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `@connection.schema_names`, one per line.
async fn schema_names(m: &Mig) -> Vec<String> {
    m.db()
        .schema()
        .schema_names()
        .await
        .unwrap_or_else(|e| panic!("schema_names: {e}"))
}

fn lines(names: &[String]) -> String {
    names.join("\n")
}

/// Drop the schemas a test uses (the `ensure` blocks, and what an aborted run left behind).
async fn drop_all(m: &Mig, names: &[&str]) {
    for name in names {
        m.execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
            .await
            .unwrap_or_else(|e| panic!("drop {name}: {e}"));
    }
}

/// Every statement the pool sends from now on.
fn record_statements(m: &Mig) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    m.db().on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.sql().trim().to_owned());
    });
    seen
}

/// `assert_queries_match(pattern)`: Rails records `nil` when a statement matches.
fn matched(seen: &Mutex<Vec<String>>, pattern: &str) -> Option<String> {
    let seen = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let hit = seen
        .iter()
        .any(|s| s.to_lowercase().contains(&pattern.to_lowercase()));
    (!hit).then(|| format!("no statement matched {pattern:?}: {seen:?}"))
}

const S3: &[&str] = &["test_schema3"];

#[tokio::test]
async fn adapters__postgresql__schema__test_create_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, S3).await;
    m.apply(|s| s.create_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    check("L125", &schema_names(&m).await.contains(&"test_schema3".to_owned()));
    drop_all(&m, S3).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_raise_create_schema_with_existing_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, S3).await;
    m.apply(|s| s.create_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    let again = m.apply(|s| s.create_schema("test_schema3")).await;
    check_err("L132", &again);
    drop_all(&m, S3).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_force_create_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, S3).await;
    m.apply(|s| s.create_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    let seen = record_statements(&m);
    m.apply(|s| s.create_schema_force("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema force: {e}"));
    check("L141", &matched(&seen, "DROP SCHEMA IF EXISTS \"test_schema3\""));
    check("L144", &schema_names(&m).await.contains(&"test_schema3".to_owned()));
    drop_all(&m, S3).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_create_schema_if_not_exists() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, S3).await;
    m.apply(|s| s.create_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    let seen = record_statements(&m);
    m.apply(|s| s.create_schema_if_not_exists("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema if_not_exists: {e}"));
    check("L151", &matched(&seen, "CREATE SCHEMA IF NOT EXISTS \"test_schema3\""));
    check("L154", &schema_names(&m).await.contains(&"test_schema3".to_owned()));
    drop_all(&m, S3).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_create_schema_raises_if_both_force_and_if_not_exists_provided(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| s.create_schema_with("test_schema3", true, true))
        .await;
    check_err("L160", &r);
}

#[tokio::test]
async fn adapters__postgresql__schema__test_drop_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, S3).await;
    m.apply(|s| s.create_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    m.apply(|s| s.drop_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("drop_schema: {e}"));
    check_match("L171", &lines(&schema_names(&m).await), r"^test_schema3$");
}

#[tokio::test]
async fn adapters__postgresql__schema__test_drop_schema_if_exists() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["some_schema"]).await;
    m.apply(|s| s.create_schema("some_schema"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    check_match("L176", &lines(&schema_names(&m).await), r"^some_schema$");
    m.apply(|s| s.drop_schema_if_exists("some_schema"))
        .await
        .unwrap_or_else(|e| panic!("drop_schema if_exists: {e}"));
    check_match("L178", &lines(&schema_names(&m).await), r"^some_schema$");
}

#[tokio::test]
async fn adapters__postgresql__schema__test_drop_schema_with_nonexisting_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let missing = m.apply(|s| s.drop_schema("idontexist")).await;
    check_err("L200", &missing);
    let quiet = m.apply(|s| s.drop_schema_if_exists("idontexist")).await;
    check_holds("L204", quiet.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__schema__test_rename_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["test_schema3", "test_schema4"]).await;
    m.apply(|s| s.create_schema("test_schema3"))
        .await
        .unwrap_or_else(|e| panic!("create_schema: {e}"));
    m.apply(|s| s.rename_schema("test_schema3", "test_schema4"))
        .await
        .unwrap_or_else(|e| panic!("rename_schema: {e}"));
    let names = lines(&schema_names(&m).await);
    check_match("L212", &names, r"^test_schema3$");
    check_match("L213", &names, r"^test_schema4$");
    drop_all(&m, &["test_schema3", "test_schema4"]).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_rename_schema_with_nonexisting_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| s.rename_schema("idontexist", "neitherdoi"))
        .await;
    check_err("L220", &r);
}

#[tokio::test]
async fn adapters__postgresql__schema__test_rename_schema_with_existing_target_name() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["test_schema3", "test_schema4"]).await;
    m.apply(|s| {
        s.create_schema("test_schema3");
        s.create_schema("test_schema4");
    })
    .await
    .unwrap_or_else(|e| panic!("create_schema: {e}"));
    let r = m
        .apply(|s| s.rename_schema("test_schema3", "test_schema4"))
        .await;
    check_err("L228", &r);
    drop_all(&m, &["test_schema3", "test_schema4"]).await;
}
