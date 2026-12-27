//! `adapters/postgresql/utils_test.rb`: `Utils.extract_schema_qualified_name` and the `Name` value (D2133).
use loco_orm::raw::quoting::QualifiedName;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;

/// A `PostgreSQL::Name` as Rails recorded it.
fn name(name: &QualifiedName) -> Value {
    let parts: Vec<&str> = name.schema().into_iter().chain([name.name()]).collect();
    json!({
        "__object": "ActiveRecord::ConnectionAdapters::PostgreSQL::Name",
        "ivars": { "@schema": name.schema(), "@identifier": name.name(), "@parts": parts },
    })
}

#[tokio::test]
async fn adapters__postgresql__utils__test_extract_schema_qualified_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cases: [(&str, Option<&str>, &str); 8] = [
        ("table_name", None, "table_name"),
        ("\"table.name\"", None, "table.name"),
        ("schema.table_name", Some("schema"), "table_name"),
        ("\"schema\".table_name", Some("schema"), "table_name"),
        ("schema.\"table_name\"", Some("schema"), "table_name"),
        ("\"schema\".\"table_name\"", Some("schema"), "table_name"),
        ("\"even spaces\".table", Some("even spaces"), "table"),
        ("schema.\"table.name\"", Some("schema"), "table.name"),
    ];
    for (n, (given, schema, expected)) in cases.into_iter().enumerate() {
        let key = if n == 0 {
            "L21".to_owned()
        } else {
            format!("L21#{n}")
        };
        let parsed = QualifiedName::parse(given);
        let same = parsed == QualifiedName::new(schema, expected);
        check(&key, &same.then(|| name(&parsed)));
    }
}

#[tokio::test]
async fn adapters__postgresql__utils__test_represents_itself_as_schema_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L31",
        &QualifiedName::new(Some("public"), "articles").to_string(),
    );
}

#[tokio::test]
async fn adapters__postgresql__utils__test_without_schema_represents_itself_as_name_only() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L36", &QualifiedName::new(None, "articles").to_string());
}

#[tokio::test]
async fn adapters__postgresql__utils__test_quoted_returns_a_string_representation_usable_in_a_query(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L40", &QualifiedName::new(None, "articles").quoted());
    check(
        "L41",
        &QualifiedName::new(Some("public"), "articles").quoted(),
    );
}

#[tokio::test]
async fn adapters__postgresql__utils__test_prevents_double_quoting() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let name = QualifiedName::new(Some("\"quoted_schema\""), "\"quoted_table\"");
    check("L46", &name.to_string());
    check("L47", &name.quoted());
}

#[tokio::test]
async fn adapters__postgresql__utils__test_equality_based_on_state() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let n = |s: Option<&str>, t: &str| QualifiedName::new(s, t);
    check(
        "L51",
        &(n(Some("access"), "users") == n(Some("access"), "users"))
            .then(|| name(&n(Some("access"), "users"))),
    );
    check(
        "L52",
        &(n(None, "users") == n(None, "users")).then(|| name(&n(None, "users"))),
    );
    check(
        "L53",
        &(n(None, "users") != n(Some("access"), "users"))
            .then(|| name(&n(Some("access"), "users"))),
    );
    check(
        "L54",
        &(n(Some("access"), "users") != n(Some("public"), "users"))
            .then(|| name(&n(Some("public"), "users"))),
    );
    check(
        "L55",
        &(n(Some("public"), "users") != n(Some("public"), "articles"))
            .then(|| name(&n(Some("public"), "articles"))),
    );
}

#[tokio::test]
async fn adapters__postgresql__utils__test_can_be_used_as_hash_key() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut hash = HashMap::new();
    hash.insert(
        QualifiedName::new(Some("schema"), "article_seq"),
        "success".to_owned(),
    );
    check(
        "L60",
        &hash
            .get(&QualifiedName::new(Some("schema"), "article_seq"))
            .cloned()
            .unwrap_or_default(),
    );
    check(
        "L61",
        &hash
            .get(&QualifiedName::new(Some("schema"), "articles"))
            .cloned(),
    );
    check(
        "L62",
        &hash
            .get(&QualifiedName::new(Some("public"), "article_seq"))
            .cloned(),
    );
}
