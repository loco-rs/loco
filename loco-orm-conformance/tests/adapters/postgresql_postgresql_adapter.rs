//! `adapters/postgresql/postgresql_adapter_test.rb`, the extension rows (`pg-extensions`).
//!
//! The trace lists whatever extensions the recording database had installed, so a
//! membership assertion (`assert_includes`) is stated as a pattern over the list
//! (`check_match`), not as the whole list.
use loco_orm::raw::{self, Cast};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn enable_hstore_in(m: &Mig, schema: Option<&str>) {
    // CASCADE: scratch tables other tests left behind hold `hstore` columns.
    m.execute("DROP EXTENSION IF EXISTS hstore CASCADE")
        .await
        .unwrap_or_else(|e| panic!("drop: {e}"));
    if let Some(schema) = schema {
        m.execute(&format!("CREATE SCHEMA {schema}"))
            .await
            .unwrap_or_else(|e| panic!("schema: {e}"));
        m.execute(&format!("CREATE EXTENSION hstore SCHEMA {schema}"))
            .await
            .unwrap_or_else(|e| panic!("create: {e}"));
    } else {
        m.execute("CREATE EXTENSION hstore")
            .await
            .unwrap_or_else(|e| panic!("create: {e}"));
    }
}

/// The ensure blocks: `DROP SCHEMA IF EXISTS .. CASCADE` and `DROP EXTENSION IF EXISTS hstore`.
async fn cleanup(m: &Mig, schema: Option<&str>) {
    if let Some(schema) = schema {
        m.execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .await
            .ok();
    }
    m.execute("DROP EXTENSION IF EXISTS hstore CASCADE")
        .await
        .ok();
    // The shared database has `hstore` installed for the other tests; put it back.
    m.execute("CREATE EXTENSION IF NOT EXISTS hstore SCHEMA public")
        .await
        .ok();
}

/// `@connection.extensions`, one entry per line.
async fn extensions_text(m: &Mig) -> String {
    m.db()
        .schema()
        .extensions()
        .await
        .unwrap_or_else(|e| panic!("extensions: {e}"))
        .join("\n")
}

/// The first column of `connection.query(sql)`, as the rows Ruby sees (`[["hstore"]]`).
async fn names(m: &Mig, sql: &str) -> Vec<Vec<String>> {
    let rs = raw::select_all(sql)
        .run()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("query: {e}"));
    rs.rows()
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| match c {
                    Cast::Text(s) => s.clone(),
                    other => panic!("not text: {other:?}"),
                })
                .collect()
        })
        .collect()
}

/// `SELECT extname FROM pg_extension`, one name per line.
async fn installed(m: &Mig) -> String {
    names(m, "SELECT extname FROM pg_extension")
        .await
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

const IN_SCHEMA: &str = "SELECT extname FROM pg_extension WHERE extnamespace = \
    (SELECT oid FROM pg_namespace WHERE nspname = 'custom_schema')";

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_extensions_omits_current_schema_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    cleanup(&m, Some("customschema")).await;
    enable_hstore_in(&m, Some("customschema")).await;
    check_match(
        "L695",
        &extensions_text(&m).await,
        r"^customschema\.hstore$",
    );
    cleanup(&m, Some("customschema")).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_extensions_includes_non_current_schema_name(
) {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    cleanup(&m, None).await;
    enable_hstore_in(&m, None).await;
    check_match("L704", &extensions_text(&m).await, r"^hstore$");
    cleanup(&m, None).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_disable_extension_with_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    cleanup(&m, Some("custom_schema")).await;
    enable_hstore_in(&m, Some("custom_schema")).await;
    check("L876", &names(&m, IN_SCHEMA).await);
    m.apply(|s| s.disable_extension("custom_schema.hstore"))
        .await
        .unwrap_or_else(|e| panic!("disable: {e}"));
    check("L880", &names(&m, IN_SCHEMA).await);
    cleanup(&m, Some("custom_schema")).await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_disable_extension_without_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    cleanup(&m, None).await;
    enable_hstore_in(&m, None).await;
    check_match("L890", &installed(&m).await, r"^hstore$");
    m.apply(|s| s.disable_extension("hstore"))
        .await
        .unwrap_or_else(|e| panic!("disable: {e}"));
    check_match("L894", &installed(&m).await, r"^hstore$");
    cleanup(&m, None).await;
}
