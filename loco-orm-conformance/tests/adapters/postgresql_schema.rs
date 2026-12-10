//! `adapters/postgresql/schema_test.rb` (`SchemaTest`): schema DDL (`pg-schema-ddl`) and the
//! rows that name a schema in a table (`pg-schema-qualified`). The schemas live in the shared
//! database, so every test drops the ones it uses first and last (Rails' `teardown`).
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::raw::quoting::quote_table_name;
use loco_orm::reflect::{DbColumn, DbDefault, Reflect};
use loco_orm::ConnectOptions;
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
    check(
        "L125",
        &schema_names(&m).await.contains(&"test_schema3".to_owned()),
    );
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
    check(
        "L141",
        &matched(&seen, "DROP SCHEMA IF EXISTS \"test_schema3\""),
    );
    check(
        "L144",
        &schema_names(&m).await.contains(&"test_schema3".to_owned()),
    );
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
    check(
        "L151",
        &matched(&seen, "CREATE SCHEMA IF NOT EXISTS \"test_schema3\""),
    );
    check(
        "L154",
        &schema_names(&m).await.contains(&"test_schema3".to_owned()),
    );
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

// ---- the fixture schemas (`SchemaTest#setup`) -------------------------------------------

const COLUMNS: [&str; 6] = [
    "id integer",
    "name character varying(50)",
    "email character varying(50)",
    "description character varying(100)",
    "name_vector tsvector",
    "moment timestamp without time zone default now()",
];

/// `Thing1`: `test_schema.things`.
#[model(table = "test_schema.things")]
pub struct Thing1 {
    #[key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing2`: `test_schema2.things`.
#[model(table = "test_schema2.things")]
pub struct Thing2 {
    #[key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing3`: `test_schema."things.table"`.
#[model(table = "test_schema.\"things.table\"")]
pub struct Thing3 {
    #[key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing4`: `test_schema."Things"`.
#[model(table = "test_schema.\"Things\"")]
pub struct Thing4 {
    #[key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing5`: `things`, read through whatever search path the connection has.
#[model(table = "things")]
pub struct Thing5 {
    #[key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `setup`: the two schemas and their tables, indexes and keys.
async fn setup() -> Mig {
    let m = Mig::new().await;
    drop_all(&m, &["test_schema", "test_schema2"]).await;
    let columns = COLUMNS.join(",");
    for sql in [
        format!("CREATE SCHEMA test_schema CREATE TABLE things ({columns})"),
        format!("CREATE TABLE test_schema.\"things.table\" ({columns})"),
        format!("CREATE TABLE test_schema.\"Things\" ({columns})"),
        format!("CREATE SCHEMA test_schema2 CREATE TABLE things ({columns})"),
        "CREATE INDEX a_index_things_on_name ON test_schema.things USING btree (name)".to_owned(),
        "CREATE INDEX a_index_things_on_name ON test_schema2.things USING btree (name)".to_owned(),
        "CREATE TABLE test_schema.table_with_pk (id serial primary key)".to_owned(),
    ] {
        m.execute(&sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    m
}

async fn teardown(m: &Mig) {
    drop_all(m, &["test_schema2", "test_schema"]).await;
}

/// `columns(table)`: `"#{name} #{type}"` plus `" default #{default}"`.
async fn columns(db: &Db, table: &str) -> Result<Vec<String>> {
    let cols: Vec<DbColumn> = db.schema().columns(table).await?;
    Ok(cols
        .iter()
        .map(|c| {
            let default = c.default.as_ref().map(|d| match d {
                DbDefault::Literal(s) | DbDefault::Expression(s) => s.clone(),
            });
            match default {
                Some(d) => format!("{} {} default {d}", c.name, c.sql_type),
                None => format!("{} {}", c.name, c.sql_type),
            }
        })
        .collect())
}

/// `with_schema_search_path(path) { .. }`: a pool whose connections have that search path.
async fn with_path(path: &[&str]) -> Db {
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    Db::connect_with(ConnectOptions::new(&url).schema_search_path(path))
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"))
}

fn is_columns(got: &Result<Vec<String>>) -> bool {
    got.as_ref()
        .is_ok_and(|g| g.iter().map(String::as_str).eq(COLUMNS))
}

#[tokio::test]
async fn adapters__postgresql__schema__test_with_schema_prefixed_table_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check_holds(
        "L299",
        is_columns(&columns(m.db(), "test_schema.things").await),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_with_schema_prefixed_capitalized_table_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check_holds(
        "L305",
        is_columns(&columns(m.db(), "test_schema.Things").await),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_with_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["test_schema"]).await;
    check_holds("L311", is_columns(&columns(&db, "things").await));
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_proper_encoding_of_table_name() {
    if rails_skipped() {
        return;
    }
    let _m = Mig::new().await;
    check("L319", &quote_table_name("table_name"));
    check("L320", &quote_table_name("\"table.name\""));
    check("L321", &quote_table_name("schema_name.table_name"));
    check("L322", &quote_table_name("schema_name.\"table.name\""));
    check("L323", &quote_table_name("\"schema.name\".table_name"));
    check("L324", &quote_table_name("\"schema.name\".\"table.name\""));
}

#[tokio::test]
async fn adapters__postgresql__schema__test_without_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `things` is in neither the scratch schema nor `public`.
    check_err("L375", &columns(m.db(), "things").await);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_ignore_nil_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let _m = Mig::new().await;
    // `with_schema_search_path nil`: an empty list keeps the server's default.
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    let db = Db::connect_with(ConnectOptions::new(&url).schema_search_path(&[])).await;
    check_holds("L379", db.is_ok());
}
