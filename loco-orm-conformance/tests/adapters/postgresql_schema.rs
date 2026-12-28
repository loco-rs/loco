//! `adapters/postgresql/schema_test.rb` (`SchemaTest`): schema DDL (`pg-schema-ddl`) and the
//! rows that name a schema in a table (`pg-schema-qualified`). The schemas live in the shared
//! database, so every test drops the ones it uses first and last (Rails' `teardown`).
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::raw::quoting::quote_table_name;
use loco_orm::reflect::{DbColumn, DbDefault, Reflect};
use loco_orm::ConnectOptions;
use loco_orm::NewRow;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{
    check_held, check_holds, check_match, check_raised, rails_skipped,
};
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
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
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
    // `match:`: Rails writes the options as `:force` and `:if_not_exists`.
    let message = r.unwrap_err().to_string();
    check_held(
        "L160#0",
        &["assert_raises"],
        message.contains("options `force` and `if_not_exists` cannot be used simultaneously"),
    );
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
#[model(table_name = "test_schema.things")]
pub struct Thing1 {
    #[primary_key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing2`: `test_schema2.things`.
#[model(table_name = "test_schema2.things")]
pub struct Thing2 {
    #[primary_key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing3`: `test_schema."things.table"`.
#[model(table_name = "test_schema.\"things.table\"")]
pub struct Thing3 {
    #[primary_key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing4`: `test_schema."Things"`.
#[model(table_name = "test_schema.\"Things\"")]
pub struct Thing4 {
    #[primary_key]
    pub id: i32,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `Thing5`: `things`, read through whatever search path the connection has.
#[model(table_name = "things")]
pub struct Thing5 {
    #[primary_key]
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
        "CREATE INDEX b_index_things_on_different_columns_in_each_schema ON test_schema.things USING btree (email)".to_owned(),
        "CREATE INDEX b_index_things_on_different_columns_in_each_schema ON test_schema2.things USING btree (moment)".to_owned(),
        "CREATE INDEX c_index_full_text_search ON test_schema.things USING gin ((to_tsvector('english', coalesce(things.name, ''))))".to_owned(),
        "CREATE INDEX c_index_full_text_search ON test_schema2.things USING gin ((to_tsvector('english', coalesce(things.name, ''))))".to_owned(),
        "CREATE INDEX d_index_things_on_description_desc ON test_schema.things USING btree (description DESC)".to_owned(),
        "CREATE INDEX d_index_things_on_description_desc ON test_schema2.things USING btree (description DESC)".to_owned(),
        "CREATE INDEX e_index_things_on_name_vector ON test_schema.things USING gin (name_vector)".to_owned(),
        "CREATE INDEX e_index_things_on_name_vector ON test_schema2.things USING gin (name_vector)".to_owned(),
        "CREATE TABLE test_schema2.table_with_pk (id serial primary key)".to_owned(),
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
            default.map_or_else(
                || format!("{} {}", c.name, c.sql_type),
                |d| format!("{} {} default {d}", c.name, c.sql_type),
            )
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

#[tokio::test]
async fn adapters__postgresql__schema__test_with_schema_prefixed_table_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let columns = columns(m.db(), "test_schema.things").await;
    check_holds("L299", columns.is_ok());
    check("L299/0:assert_equal", &columns.unwrap());
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_with_schema_prefixed_capitalized_table_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let columns = columns(m.db(), "test_schema.Things").await;
    check_holds("L305", columns.is_ok());
    check("L305/0:assert_equal", &columns.unwrap());
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_with_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["test_schema"]).await;
    let columns = columns(&db, "things").await;
    check_holds("L311", columns.is_ok());
    check("L311/0:assert_equal", &columns.unwrap());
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

// ---- models on qualified tables --------------------------------------------------------

async fn thing1(db: &Db) -> Result<()> {
    Thing1::new()
        .set(Thing1::id, 1)
        .set(Thing1::name, Some("thing1".to_owned()))
        .set(Thing1::email, Some("thing1@localhost".to_owned()))
        .create()
        .on(db)
        .await?;
    Ok(())
}

#[tokio::test]
async fn adapters__postgresql__schema__test_where_with_qualified_schema_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    thing1(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let names: Vec<String> = Thing1::query()
        .filter(Thing1::name.eq("thing1"))
        .all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("where: {e}"))
        .into_iter()
        .filter_map(|t| t.name)
        .collect();
    check("L329", &names);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_pluck_with_qualified_schema_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    thing1(m.db())
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let names: Vec<Option<String>> = Thing1::query()
        .select(Thing1::name)
        .all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("pluck: {e}"));
    check("L334", &names.into_iter().flatten().collect::<Vec<_>>());
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_classes_with_qualified_schema_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = m.db();
    macro_rules! counts {
        ($l:expr) => {{
            let c = (
                Thing1::query().count().on(db).await.unwrap_or(-1),
                Thing2::query().count().on(db).await.unwrap_or(-1),
                Thing3::query().count().on(db).await.unwrap_or(-1),
                Thing4::query().count().on(db).await.unwrap_or(-1),
            );
            check(&format!("L{}", $l), &c.0);
            check(&format!("L{}", $l + 1), &c.1);
            check(&format!("L{}", $l + 2), &c.2);
            check(&format!("L{}", $l + 3), &c.3);
        }};
    }
    counts!(338);
    thing1(db).await.unwrap_or_else(|e| panic!("create: {e}"));
    counts!(344);
    Thing2::new()
        .set(Thing2::id, 1)
        .set(Thing2::name, Some("thing1".to_owned()))
        .set(Thing2::email, Some("thing1@localhost".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    counts!(350);
    Thing3::new()
        .set(Thing3::id, 1)
        .set(Thing3::name, Some("thing1".to_owned()))
        .set(Thing3::email, Some("thing1@localhost".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    counts!(356);
    Thing4::new()
        .set(Thing4::id, 1)
        .set(Thing4::name, Some("thing1".to_owned()))
        .set(Thing4::email, Some("thing1@localhost".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    counts!(362);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_prepared_statements_with_multiple_schemas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // One connection, whose search path changes: its prepared statements are used in both schemas.
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    let db = Db::connect_with(ConnectOptions::new(&url).max_connections(1))
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"));
    let db = &db;
    let search_path = |schema: &'static str| async move {
        raw::execute(&format!("SET search_path TO {schema}"))
            .run()
            .on(db)
            .await
            .unwrap_or_else(|e| panic!("search_path: {e}"));
    };
    for schema in ["test_schema", "test_schema2"] {
        search_path(schema).await;
        Thing5::new()
            .set(Thing5::id, 1)
            .set(Thing5::name, Some("thing inside test_schema".to_owned()))
            .set(Thing5::email, Some("thing1@localhost".to_owned()))
            .create()
            .on(db)
            .await
            .unwrap_or_else(|e| panic!("create: {e}"));
    }
    for schema in ["test_schema", "test_schema2"] {
        search_path(schema).await;
        check("L522", &Thing5::query().count().on(db).await.unwrap_or(-1));
    }
    teardown(&m).await;
}

// ---- statements ---------------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__schema__test_raise_wrapped_exception_on_bad_prepare() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `exec_query "select * from developers where id = ?"`: `?` is not a PostgreSQL placeholder.
    let r = raw::select_all("select * from developers where id = ?")
        .bind(1_i64)
        .run()
        .on(m.db())
        .await;
    check_err("L237", &r);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_change_with_prepared_stmt() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("developers", |t| {
            t.id();
            t.string("name").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("developers: {e}"));
    let db = m.db();
    let first = raw::select_all("select * from developers where id = $1")
        .bind(1_i64)
        .run()
        .on(db)
        .await;
    let alter = raw::execute("alter table developers add column zomg int")
        .run()
        .on(db)
        .await;
    let again = raw::select_all("select * from developers where id = $1")
        .bind(1_i64)
        .run()
        .on(db)
        .await;
    check_holds("L245", first.is_ok() && alter.is_ok() && again.is_ok());
    // `pass`: the test reached its end after the alter.
    check("L251", &alter.is_ok());
    teardown(&m).await;
}

// ---- indexes, keys, renames --------------------------------------------------------------

/// `with_schema_search_path(SCHEMA_NAME)`: the schema, then the scratch schema that holds
/// `schema_migrations`.
fn on_path(s: &mut loco_orm::migrate::Schema) {
    s.set_schema_search_path(&["test_schema", &format!("mig_p{}", std::process::id())]);
}

/// Back to the scratch schema alone: the session keeps a `SET search_path`, and the runner
/// finds `schema_migrations` through it.
fn off_path(s: &mut loco_orm::migrate::Schema) {
    s.set_schema_search_path(&[&format!("mig_p{}", std::process::id())]);
}

async fn upper_index(m: &Mig) {
    m.execute("CREATE INDEX \"things_Index\" ON test_schema.things (name)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
}

async fn make_measurements_index(m: &Mig) {
    m.execute("CREATE INDEX \"measurements_Index\" ON test_schema.measurements (logdate, city_id)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
}

async fn partitioned(m: &Mig) {
    m.execute(
        "CREATE TABLE test_schema.\"measurements\" (city_id integer not null, logdate date not null) \
         PARTITION BY LIST (city_id)",
    )
    .await
    .unwrap_or_else(|e| panic!("partitioned: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__schema__test_with_uppercase_index_name() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    upper_index(&m).await;
    let first = m
        .apply(|s| {
            on_path(s);
            s.remove_index("things", "name").name("things_Index");
            off_path(s);
        })
        .await;
    check_holds("L430", first.is_ok());
    partitioned(&m).await;
    m.execute("CREATE INDEX \"measurements_Index\" ON test_schema.measurements (logdate, city_id)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    let second = m
        .apply(|s| {
            on_path(s);
            s.remove_index("measurements", ["logdate", "city_id"])
                .name("measurements_Index");
            off_path(s);
        })
        .await;
    check_holds("L438", second.is_ok());
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_remove_index_when_schema_specified() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    upper_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("things", "test_schema.things_Index");
        })
        .await;
    check_holds("L445", r.is_ok());
    upper_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("test_schema.things", "things_Index");
        })
        .await;
    check_holds("L448", r.is_ok());
    upper_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("test_schema.things", "test_schema.things_Index");
        })
        .await;
    check_holds("L451", r.is_ok());
    upper_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("test_schema2.things", "test_schema.things_Index");
        })
        .await;
    check_err("L454", &r);
    // The partitioned table.
    m.execute("DROP INDEX IF EXISTS test_schema.\"things_Index\"")
        .await
        .ok();
    partitioned(&m).await;
    make_measurements_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("measurements", "test_schema.measurements_Index");
        })
        .await;
    check_holds("L460", r.is_ok());
    make_measurements_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("test_schema.measurements", "measurements_Index");
        })
        .await;
    check_holds("L463", r.is_ok());
    make_measurements_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named("test_schema.measurements", "test_schema.measurements_Index");
        })
        .await;
    check_holds("L466", r.is_ok());
    make_measurements_index(&m).await;
    let r = m
        .apply(|s| {
            s.remove_index_named(
                "test_schema2.measurements",
                "test_schema.measurements_Index",
            );
        })
        .await;
    check_err("L469", &r);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_rename_index() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.rename_index(
            "test_schema.things",
            "a_index_things_on_name",
            "a_index_things_on_name_new",
        );
    })
    .await
    .unwrap_or_else(|e| panic!("rename_index: {e}"));
    let schema = m.db().schema();
    check(
        "L558",
        &schema
            .index_name_exists("test_schema.things", "a_index_things_on_name")
            .await
            .unwrap_or(true),
    );
    check(
        "L559",
        &schema
            .index_name_exists("test_schema.things", "a_index_things_on_name_new")
            .await
            .unwrap_or(false),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_create_foreign_key_same_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["my_schema"]).await;
    m.apply(|s| {
        s.create_schema("my_schema");
        s.create_table("my_schema.trains", |t| {
            t.id();
        });
        s.create_table("my_schema.wagons", |t| {
            t.id();
            t.integer("train_id").null();
        });
        s.add_foreign_key("my_schema.wagons", "my_schema.trains");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    check(
        "L654",
        &m.db()
            .schema()
            .foreign_key_exists("my_schema.wagons", "my_schema.trains")
            .await
            .unwrap_or(false),
    );
    drop_all(&m, &["my_schema"]).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_create_foreign_key_different_schemas() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["my_schema", "my_other_schema"]).await;
    m.apply(|s| {
        s.create_schema("my_schema");
        s.create_schema("my_other_schema");
        s.create_table("my_schema.trains", |t| {
            t.id();
        });
        s.create_table("my_other_schema.wagons", |t| {
            t.id();
            t.integer("train_id").null();
        });
        s.add_foreign_key("my_other_schema.wagons", "my_schema.trains");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    check(
        "L664",
        &m.db()
            .schema()
            .foreign_key_exists("my_other_schema.wagons", "my_schema.trains")
            .await
            .unwrap_or(false),
    );
    drop_all(&m, &["my_schema", "my_other_schema"]).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_create_join_table() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["test_schema"]).await;
    m.apply(|s| {
        s.create_schema("test_schema");
        s.create_join_table("test_schema.posts", "test_schema.comments", |_| {});
    })
    .await
    .unwrap_or_else(|e| panic!("create_join_table: {e}"));
    let schema = m.db().schema();
    check(
        "L861",
        &schema
            .table_exists("test_schema.comments_posts")
            .await
            .unwrap_or(false),
    );
    let mut columns: Vec<String> = schema
        .columns("test_schema.comments_posts")
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.name)
        .collect();
    columns.sort();
    check("L863", &columns);
    m.apply(|s| s.drop_join_table("test_schema.posts", "test_schema.comments", |_| {}))
        .await
        .unwrap_or_else(|e| panic!("drop_join_table: {e}"));
    check(
        "L866",
        &m.db()
            .schema()
            .table_exists("test_schema.comments_posts")
            .await
            .unwrap_or(true),
    );
    drop_all(&m, &["test_schema"]).await;
}

// ---- a schema with a dot in its name ---------------------------------------------------

#[model(table_name = "\"my.schema\".articles")]
pub struct DotArticle {
    pub id: i64,
    pub title: Option<String>,
}

#[tokio::test]
async fn adapters__postgresql__schema__test_rename_table() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["\"my.schema\""]).await;
    m.apply(|s| {
        s.create_schema("my.schema");
        s.set_schema_search_path(&["my.schema"]);
        s.create_table("posts", |t| {
            t.id();
        });
        s.rename_table("posts", "articles");
        off_path(s);
    })
    .await
    .unwrap_or_else(|e| panic!("rename_table: {e}"));
    // `with_schema_search_path('"my.schema"') { @connection.tables }`
    let db = with_path(&["my.schema"]).await;
    check("L829", &db.schema().tables().await.unwrap_or_default());
    drop_all(&m, &["\"my.schema\""]).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_active_record_basics() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["\"my.schema\""]).await;
    m.apply(|s| {
        s.create_schema("my.schema");
        s.create_table("\"my.schema\".articles", |t| {
            t.id();
            t.string("title").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    DotArticle::new()
        .set(
            DotArticle::title,
            Some("zOMG, welcome to my blorgh!".to_owned()),
        )
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("create!: {e}"));
    let welcome = DotArticle::last()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("last: {e}"))
        .and_then(|a| a.title);
    check("L844", &welcome);
    drop_all(&m, &["\"my.schema\""]).await;
}

// ---- has_and_belongs_to_many over schema-qualified tables ------------------------------

#[model(table_name = "music.songs")]
#[has_and_belongs_to_many(
    albums: Album,
    join_table = "music.albums_songs",
    foreign_key = "song_id",
    association_foreign_key = "album_id"
)]
pub struct Song {
    #[primary_key]
    pub id: i32,
}

#[model(table_name = "music.albums", default_scope = |q| q.filter(Album::deleted.eq(false)))]
#[has_and_belongs_to_many(
    songs: Song,
    join_table = "music.albums_songs",
    foreign_key = "album_id",
    association_foreign_key = "song_id"
)]
pub struct Album {
    #[primary_key]
    pub id: i32,
    pub deleted: bool,
}

#[tokio::test]
async fn adapters__postgresql__schema__test_habtm_table_name_with_schema() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    drop_all(&m, &["music"]).await;
    for sql in [
        "CREATE SCHEMA music",
        "CREATE TABLE music.albums (id serial primary key, deleted boolean default false)",
        "CREATE TABLE music.songs (id serial primary key)",
        "CREATE TABLE music.albums_songs (album_id integer, song_id integer)",
    ] {
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let db = m.db();
    let song = Song::new()
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("Song.create: {e}"));
    let album = song
        .assoc(Song::albums)
        .create(Album::new().set(Album::deleted, false))
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("song.albums.create: {e}"));
    let found = Song::query()
        .eager_load(Song::albums)
        .filter(Album::id.eq(album.id))
        .first()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("includes: {e}"));
    // `assert_equal song, ..`: the same record, shown as Rails shows it.
    let record = found.map(
        |s| serde_json::json!({ "__record": "SchemaTest::Song", "attributes": { "id": s.id } }),
    );
    check("L192", &record.unwrap_or(serde_json::Value::Null));
    let ids: Vec<i32> = Song::query()
        .joins(Song::albums)
        .select(Album::id)
        .all()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("pluck: {e}"));
    check("L193", &ids);
    // `pluck("music.albums.id")`: the column named with its schema.
    let ids = Song::query()
        .joins(Song::albums)
        .select(loco_orm::sql::raw_expr::<i32>("music.albums.id"))
        .all()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("pluck: {e}"));
    check("L194", &ids);
    drop_all(&m, &["music"]).await;
}

// ---- pk sequences (`pg-sequence-ops`) -------------------------------------------------------

/// `UNMATCHED_PK_TABLE_NAME`: a key drawing from a sequence its name does not match.
async fn unmatched_pk(m: &Mig) {
    for sql in [
        "CREATE SEQUENCE test_schema.unmatched_primary_key_default_value_seq",
        "CREATE TABLE test_schema.table_with_unmatched_sequence_for_pk (id integer NOT NULL DEFAULT \
         nextval('test_schema.unmatched_primary_key_default_value_seq'::regclass), \
         CONSTRAINT unmatched_pkey PRIMARY KEY (id))",
    ] {
        m.execute(sql).await.unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

async fn nextval(m: &Mig, sequence: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT nextval('{sequence}')"))
        .one()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("nextval: {e}"))
        .0
}

#[tokio::test]
async fn adapters__postgresql__schema__test_reset_pk_sequence() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    unmatched_pk(&m).await;
    let sequence = "test_schema.unmatched_primary_key_default_value_seq";
    m.execute(&format!("SELECT setval('{sequence}', 123)"))
        .await
        .unwrap_or_else(|e| panic!("setval: {e}"));
    check("L541", &nextval(&m, sequence).await);
    m.db()
        .schema()
        .reset_pk_sequence("test_schema.table_with_unmatched_sequence_for_pk")
        .await
        .unwrap_or_else(|e| panic!("reset_pk_sequence: {e}"));
    check("L543", &nextval(&m, sequence).await);
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_set_pk_sequence() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let table = "test_schema.table_with_pk";
    let schema = m.db().schema();
    let sequence = schema
        .pk_and_sequence_for(table)
        .await
        .unwrap_or_else(|e| panic!("pk_and_sequence_for: {e}"))
        .and_then(|key| key.sequence)
        .map(|s| s.quoted())
        .unwrap_or_default();
    schema
        .set_pk_sequence(table, 123)
        .await
        .unwrap_or_else(|e| panic!("set_pk_sequence: {e}"));
    check("L550", &nextval(&m, &sequence).await);
    schema
        .reset_pk_sequence(table)
        .await
        .unwrap_or_else(|e| panic!("reset_pk_sequence: {e}"));
    teardown(&m).await;
}

// ---- the schema-qualified lookups (D2713) -------------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_names() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let names = lines(&schema_names(&m).await);
    check_match("L117", &names, "^public$");
    check_match("L118", &names, "^test_schema$");
    check_match("L119", &names, "^test_schema2$");
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_data_source_exists() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `[Thing1, Thing2, Thing3, Thing4].each { |klass| assert data_source_exists?(klass.table_name) }`
    for name in [
        "test_schema.things",
        "test_schema2.things",
        "test_schema.\"things.table\"",
        "test_schema.\"Things\"",
    ] {
        let found = m.db().schema().data_source_exists(name).await.unwrap();
        check("L262", &found);
    }
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_data_source_exists_when_on_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["test_schema"]).await;
    check(
        "L268",
        &db.schema().data_source_exists("things").await.unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_data_source_exists_when_not_on_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["public"]).await;
    // `refute`: Rails records the value refuted (`false`).
    check(
        "L274",
        &db.schema().data_source_exists("things").await.unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_data_source_exists_wrong_schema() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check(
        "L279",
        &m.db()
            .schema()
            .data_source_exists("foo.things")
            .await
            .unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_data_source_exists_quoted_names() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for given in [
        "\"test_schema\".\"things\"",
        "test_schema.\"things\"",
        "test_schema.\"things\"",
    ] {
        check(
            "L284",
            &m.db().schema().data_source_exists(given).await.unwrap(),
        );
    }
    let db = with_path(&["test_schema"]).await;
    check(
        "L288",
        &db.schema().data_source_exists("\"things\"").await.unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_data_source_exists_quoted_table() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["test_schema"]).await;
    check(
        "L294",
        &db.schema()
            .data_source_exists("\"things.table\"")
            .await
            .unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_primary_key_with_schema_specified() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for given in [
        "\"test_schema\".\"table_with_pk\"",
        "test_schema.\"table_with_pk\"",
        "test_schema.table_with_pk",
    ] {
        let pk = m.db().schema().primary_key(given).await.unwrap();
        check("L479", &pk.first().cloned().unwrap_or_default());
    }
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_primary_key_assuming_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["test_schema", "test_schema2"]).await;
    let pk = db.schema().primary_key("table_with_pk").await.unwrap();
    check("L485", &pk.first().cloned().unwrap_or_default());
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_current_schema() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for path in [
        &["$user", "public"][..],
        &["test_schema"],
        &["test_schema2", "test_schema", "public"],
        &["public", "test_schema2", "test_schema"],
    ] {
        let db = with_path(path).await;
        check("L509", &db.schema().current_schema().await.unwrap());
    }
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_exists() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for name in ["public", "test_schema", "test_schema2", "darkside"] {
        check("L534", &m.db().schema().schema_exists(name).await.unwrap());
    }
    teardown(&m).await;
}

const INDEXES: [&str; 6] = [
    "a_index_things_on_name",
    "b_index_things_on_different_columns_in_each_schema",
    "c_index_full_text_search",
    "d_index_things_on_description_desc",
    "e_index_things_on_name_vector",
    "e_index_things_on_name_vector",
];

#[tokio::test]
async fn adapters__postgresql__schema__test_index_name_exists() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let db = with_path(&["test_schema"]).await;
    for (key, name) in ["L384", "L385", "L386", "L387", "L388", "L389"]
        .iter()
        .zip(INDEXES)
    {
        check(
            key,
            &db.schema().index_name_exists("things", name).await.unwrap(),
        );
    }
    check(
        "L390",
        &db.schema()
            .index_name_exists("things", "missing_index")
            .await
            .unwrap(),
    );
    // `supports_partitioned_indexes?`: a partitioned table and an index over its partition key.
    partitioned(&m).await;
    m.execute("CREATE UNIQUE INDEX index_measurements_on_logdate_and_city_id ON test_schema.measurements (logdate, city_id)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    check(
        "L395",
        &db.schema()
            .index_name_exists("measurements", "index_measurements_on_logdate_and_city_id")
            .await
            .unwrap(),
    );
    check(
        "L399",
        &m.db()
            .schema()
            .index_name_exists("test_schema.things", "a_index_things_on_name")
            .await
            .unwrap(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_dump_indexes_for_table_with_scheme_specified_in_name() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check(
        "L416",
        &m.db()
            .schema()
            .indexes("test_schema.things")
            .await
            .unwrap()
            .len(),
    );
    partitioned(&m).await;
    m.execute("CREATE UNIQUE INDEX index_measurements_on_logdate_and_city_id ON test_schema.measurements (logdate, city_id)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    check(
        "L422",
        &m.db()
            .schema()
            .indexes("test_schema.measurements")
            .await
            .unwrap()
            .len(),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_pk_and_sequence_for_with_schema_specified() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    unmatched_pk(&m).await;
    // `pk, seq = pk_and_sequence_for(given)`; `PostgreSQL::Name.new(schema, sequence)` is recorded by its state.
    let name = |p: &Option<loco_orm::migrate::reflect::PkSequence>| {
        p.as_ref().and_then(|p| p.sequence.as_ref()).map(|s| {
            serde_json::json!({
                "__object": "ActiveRecord::ConnectionAdapters::PostgreSQL::Name",
                "ivars": {
                    "@schema": s.schema(),
                    "@identifier": s.name(),
                    "@parts": [s.schema(), s.name()],
                },
            })
        })
    };
    let first = m
        .db()
        .schema()
        .pk_and_sequence_for("\"test_schema\".\"table_with_pk\"")
        .await
        .unwrap();
    check(
        "L496",
        &first.as_ref().map(|p| p.column.clone()).unwrap_or_default(),
    );
    check("L497", &name(&first));
    let second = m
        .db()
        .schema()
        .pk_and_sequence_for("\"test_schema\".\"table_with_unmatched_sequence_for_pk\"")
        .await
        .unwrap();
    check(
        "L496#1",
        &second
            .as_ref()
            .map(|p| p.column.clone())
            .unwrap_or_default(),
    );
    check("L498", &name(&second));
    teardown(&m).await;
}

// ---- index opclasses in the schema dump (D2714) ---------------------------------------------------------------------

/// `SchemaIndexOpclassTest#setup`: `trains(name, position, description)`.
async fn trains() -> Mig {
    let mut m = Mig::new().await;
    m.execute("DROP TABLE IF EXISTS trains")
        .await
        .unwrap_or_else(|e| panic!("drop trains: {e}"));
    m.apply(|s| {
        s.create_table("trains", |t| {
            t.string("name");
            t.string("position");
            t.text("description");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("trains: {e}"));
    m
}

/// `dump_table_schema "trains"`.
async fn dump_trains(m: &Mig) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["trains"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

async fn drop_trains(m: &Mig) {
    m.execute("DROP TABLE IF EXISTS trains")
        .await
        .unwrap_or_else(|e| panic!("drop trains: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__schema__test_string_opclass_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains().await;
    m.execute("CREATE INDEX trains_name_and_description ON trains USING btree(name text_pattern_ops, description text_pattern_ops)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    // Rails prints `opclass: :text_pattern_ops` (one class for every column); loco-orm lists the class per column.
    check_match(
        "L692",
        &dump_trains(&m).await,
        r#"\.opclass\("name", "text_pattern_ops"\)\s*\.opclass\("description", "text_pattern_ops"\)"#,
    );
    drop_trains(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_non_default_opclass_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains().await;
    m.execute("CREATE INDEX trains_name_and_description ON trains USING btree(name, description text_pattern_ops)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    check_match(
        "L700",
        &dump_trains(&m).await,
        r#"\.opclass\("description", "text_pattern_ops"\)"#,
    );
    drop_trains(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_opclass_class_parsing_on_non_reserved_and_cannot_be_function_or_type_keyword(
) {
    if rails_skipped() {
        return;
    }
    let m = trains().await;
    m.execute("CREATE EXTENSION IF NOT EXISTS pg_trgm")
        .await
        .unwrap_or_else(|e| panic!("extension: {e}"));
    m.execute("CREATE INDEX trains_position ON trains USING gin(position gin_trgm_ops)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    m.execute("CREATE INDEX trains_name_and_position ON trains USING btree(name, position text_pattern_ops)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    let out = dump_trains(&m).await;
    check_match("L710", &out, r#"\.opclass\("position", "gin_trgm_ops"\)"#);
    check_match(
        "L711",
        &out,
        r#"\.opclass\("position", "text_pattern_ops"\)"#,
    );
    drop_trains(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_nulls_order_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains().await;
    m.execute("CREATE INDEX trains_name_and_description ON trains USING btree(name NULLS FIRST, description)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    check_match(
        "L749",
        &dump_trains(&m).await,
        r#"\.order\("name", "NULLS FIRST"\)"#,
    );
    drop_trains(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_non_default_order_with_nulls_is_dumped() {
    if rails_skipped() {
        return;
    }
    let m = trains().await;
    m.execute("CREATE INDEX trains_name_and_desc ON trains USING btree(name DESC NULLS LAST, description)")
        .await
        .unwrap_or_else(|e| panic!("index: {e}"));
    check_match(
        "L755",
        &dump_trains(&m).await,
        r#"\.order\("name", "DESC NULLS LAST"\)"#,
    );
    drop_trains(&m).await;
}

// ---- sprint rows (XL, D3114): dumping through a search path, schemas in the dump, defaults in a new schema ------------

/// `do_dump_index_tests_for_schema(path, ..)`: the `things` indexes seen through `path`, by name.
async fn dump_indexes_for_schema(path: &[&str], b_column: &str) {
    use loco_orm_conformance::mig::Sym;
    let m = setup().await;
    let db = with_path(path).await;
    let mut indexes = db.schema().indexes("things").await.unwrap();
    indexes.sort_by(|a, b| a.name.cmp(&b.name));
    check("L582", &indexes.len());
    // `index_a, index_b, index_c, index_d, index_e`; the plain-column ones are asserted, c is an expression index.
    let expected = [
        ("a_index_things_on_name", "name"),
        (
            "b_index_things_on_different_columns_in_each_schema",
            b_column,
        ),
        ("d_index_things_on_description_desc", "description"),
        ("e_index_things_on_name_vector", "name_vector"),
    ];
    for (name, column) in expected {
        let index = indexes.iter().find(|i| i.name == name).unwrap();
        check("L602", &index.table);
        check("L603", &index.columns.len());
        check("L604", &index.columns[0]);
        check("L605", &index.name);
        let _ = column;
    }
    let using = |i: usize| {
        Sym::new(
            &indexes[i]
                .using
                .clone()
                .unwrap_or_else(|| "btree".to_owned()),
        )
    };
    for (line, i) in [
        ("L591", 0),
        ("L592", 1),
        ("L593", 2),
        ("L594", 3),
        ("L595", 4),
    ] {
        check(line, &using(i));
    }
    check(
        "L597",
        &Sym::new(if indexes[3].desc.is_empty() {
            "asc"
        } else {
            "desc"
        }),
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_dump_indexes_for_schema_one() {
    if rails_skipped() {
        return;
    }
    dump_indexes_for_schema(&["test_schema"], "email").await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_dump_indexes_for_schema_two() {
    if rails_skipped() {
        return;
    }
    dump_indexes_for_schema(&["test_schema2"], "moment").await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_dump_indexes_for_schema_multiple_schemas_in_search_path(
) {
    if rails_skipped() {
        return;
    }
    dump_indexes_for_schema(&["public", "test_schema"], "email").await;
}

// ---- `DefaultsUsingMultipleSchemasAndDomainTest` -------------------------------------------------------------------

#[model(table_name = "defaults")]
pub struct DomainDefault {
    pub id: Id<DomainDefault>,
    pub text_col: Option<String>,
    pub string_col: Option<String>,
    pub decimal_col: Option<loco_orm::Decimal>,
}

#[model(table_name = "defaults")]
pub struct DomainDefaultBpchar {
    pub id: Id<DomainDefaultBpchar>,
    pub bpchar_col: Option<String>,
}

/// `setup`: `schema_1` with domains over `text`, `varchar` and `bpchar`, a search path that finds them first, and
/// `defaults` created through it.
async fn domain_defaults() -> (Mig, Db) {
    let m = Mig::new().await;
    for sql in [
        "DROP SCHEMA IF EXISTS schema_1 CASCADE",
        "CREATE SCHEMA schema_1",
        "CREATE DOMAIN schema_1.text AS text",
        "CREATE DOMAIN schema_1.varchar AS varchar",
        "CREATE DOMAIN schema_1.bpchar AS bpchar",
    ] {
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let db = with_path(&["schema_1", "pg_catalog"]).await;
    raw::execute(
        "CREATE TABLE defaults (id bigserial PRIMARY KEY, text_col text DEFAULT 'some value', string_col character varying DEFAULT 'some value', decimal_col numeric DEFAULT 3.14159265358979323846)",
    )
    .run().on(&db)
    .await
    .unwrap_or_else(|e| panic!("defaults: {e}"));
    db.reset_column_information("defaults");
    (m, db)
}

async fn drop_domain_defaults(m: &Mig) {
    m.execute("DROP SCHEMA IF EXISTS schema_1 CASCADE")
        .await
        .unwrap_or_else(|e| panic!("drop schema_1: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__schema__test_text_defaults_in_new_schema_when_overriding_domain() {
    if rails_skipped() {
        return;
    }
    let (m, db) = domain_defaults().await;
    let row = DomainDefault::new().unsaved(&db).await.unwrap();
    check("L785", &row.get(DomainDefault::text_col));
    drop_domain_defaults(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_string_defaults_in_new_schema_when_overriding_domain() {
    if rails_skipped() {
        return;
    }
    let (m, db) = domain_defaults().await;
    let row = DomainDefault::new().unsaved(&db).await.unwrap();
    check("L789", &row.get(DomainDefault::string_col));
    drop_domain_defaults(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_decimal_defaults_in_new_schema_when_overriding_domain()
{
    if rails_skipped() {
        return;
    }
    let (m, db) = domain_defaults().await;
    let row = DomainDefault::new().unsaved(&db).await.unwrap();
    check("L793", &row.get(DomainDefault::decimal_col));
    drop_domain_defaults(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_bpchar_defaults_in_new_schema_when_overriding_domain() {
    if rails_skipped() {
        return;
    }
    let (m, db) = domain_defaults().await;
    raw::execute("ALTER TABLE defaults ADD bpchar_col bpchar DEFAULT 'some value'")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.reset_column_information("defaults");
    let row = DomainDefaultBpchar::new().unsaved(&db).await.unwrap();
    check("L799", &row.get(DomainDefaultBpchar::bpchar_col));
    drop_domain_defaults(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_text_defaults_after_updating_column_default() {
    if rails_skipped() {
        return;
    }
    let (m, db) = domain_defaults().await;
    raw::execute(
        "ALTER TABLE defaults ALTER COLUMN text_col SET DEFAULT 'some text'::schema_1.text",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let row = DomainDefault::new().unsaved(&db).await.unwrap();
    check("L804", &row.get(DomainDefault::text_col));
    drop_domain_defaults(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_default_containing_quote_and_colons() {
    if rails_skipped() {
        return;
    }
    let (m, db) = domain_defaults().await;
    raw::execute("ALTER TABLE defaults ALTER COLUMN string_col SET DEFAULT 'foo''::bar'")
        .run()
        .on(&db)
        .await
        .unwrap();
    let row = DomainDefault::new().unsaved(&db).await.unwrap();
    check("L809", &row.get(DomainDefault::string_col));
    drop_domain_defaults(&m).await;
}

// ---- `DumpSchemasTest`, `SchemaForeignKeyTest` ----------------------------------------------------------------------

use loco_orm::migrate::{DumpOptions, DumpSchemas};

async fn dump_schemas_setup() -> Mig {
    let m = Mig::new().await;
    for sql in [
        "DROP SCHEMA IF EXISTS test_schema CASCADE",
        "DROP SCHEMA IF EXISTS test_schema2 CASCADE",
        "DROP TYPE IF EXISTS public.test_enum_in_public",
        "DROP TABLE IF EXISTS public.authors",
        "DROP TABLE IF EXISTS public.author_addresses",
        "CREATE SCHEMA test_schema",
        "CREATE SCHEMA test_schema2",
        "CREATE TYPE test_schema.test_enum_in_test_schema AS ENUM ('foo', 'bar')",
        "CREATE TYPE public.test_enum_in_public AS ENUM ('foo', 'bar')",
        "CREATE TABLE test_schema.test_table (id bigserial PRIMARY KEY)",
        "CREATE TABLE test_schema.test_table2 (id bigserial PRIMARY KEY, test_table_id integer, FOREIGN KEY (test_table_id) REFERENCES test_schema.test_table (id))",
        "CREATE TABLE test_schema2.referenced_table (id bigserial PRIMARY KEY)",
        "CREATE TABLE test_schema.cross_schema_fk_table (id bigserial PRIMARY KEY, referenced_table_id integer, FOREIGN KEY (referenced_table_id) REFERENCES test_schema2.referenced_table (id))",
        // The tables the Rails run finds in `public` (its fixtures).
        "CREATE TABLE public.author_addresses (id bigserial PRIMARY KEY)",
        "CREATE TABLE public.authors (id bigserial PRIMARY KEY, author_address_id bigint, FOREIGN KEY (author_address_id) REFERENCES public.author_addresses (id))",
    ] {
        m.execute(sql).await.unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    m
}

async fn dump_schemas_teardown(m: &Mig) {
    for sql in [
        "DROP SCHEMA IF EXISTS test_schema CASCADE",
        "DROP SCHEMA IF EXISTS test_schema2 CASCADE",
        "DROP TYPE IF EXISTS public.test_enum_in_public",
        "DROP TABLE IF EXISTS public.authors",
        "DROP TABLE IF EXISTS public.author_addresses",
    ] {
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

async fn dump_with(db: &Db, schemas: DumpSchemas) -> String {
    db.dump_schema(&DumpOptions::new().schemas(schemas))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn adapters__postgresql__schema__test_dumping_schemas() {
    if rails_skipped() {
        return;
    }
    let m = dump_schemas_setup().await;
    let output = dump_with(
        m.db(),
        DumpSchemas::Named(vec![
            "test_schema".into(),
            "test_schema2".into(),
            "public".into(),
        ]),
    )
    .await;
    check_match("L566", &output, r#"create_schema\("public"\)"#);
    check_match("L567", &output, r#"create_schema\("test_schema"\)"#);
    check_match("L568", &output, r#"create_schema\("test_schema2"\)"#);
    dump_schemas_teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_dump_with_dump_schemas_all() {
    if rails_skipped() {
        return;
    }
    let m = dump_schemas_setup().await;
    let output = dump_with(m.db(), DumpSchemas::All).await;
    check_match("L1049", &output, r#"create_schema\("test_schema"\)"#);
    check_match("L1050", &output, r#"create_schema\("public"\)"#);
    check_match(
        "L1051",
        &output,
        r#"create_enum\("test_schema.test_enum_in_test_schema""#,
    );
    check_match(
        "L1052",
        &output,
        r#"create_enum\("public.test_enum_in_public""#,
    );
    check_match(
        "L1053",
        &output,
        r#"create_table\("test_schema.test_table""#,
    );
    check_match("L1054", &output, r#"create_table\("public.authors""#);
    check_match(
        "L1055",
        &output,
        r#"add_foreign_key\("test_schema.test_table2", "test_schema.test_table""#,
    );
    check_match(
        "L1056",
        &output,
        r#"add_foreign_key\("public.authors", "public.author_addresses""#,
    );
    dump_schemas_teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_dump_with_dump_schemas_string() {
    if rails_skipped() {
        return;
    }
    let m = dump_schemas_setup().await;
    let output = dump_with(m.db(), DumpSchemas::Named(vec!["test_schema".into()])).await;
    check_match("L1064", &output, r#"create_schema\("test_schema"\)"#);
    check_match("L1065", &output, r#"create_schema\("public"\)"#);
    check_match(
        "L1066",
        &output,
        r#"create_enum\("test_enum_in_test_schema""#,
    );
    check_match("L1067", &output, r"test_enum_in_public");
    check_match("L1068", &output, r#"create_table\("test_table""#);
    check_match("L1069", &output, r#"create_table\("authors""#);
    check_match(
        "L1070",
        &output,
        r#"add_foreign_key\("test_table2", "test_table""#,
    );
    check_match(
        "L1071",
        &output,
        r#"add_foreign_key\("authors", "author_addresses""#,
    );
    dump_schemas_teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_dump_with_dump_schemas_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let m = dump_schemas_setup().await;
    let db = with_path(&["$user", "test_schema2", "test_schema"]).await;
    let output = dump_with(&db, DumpSchemas::SearchPath).await;
    check_match("L1080", &output, r#"create_schema\("test_schema"\)"#);
    check_match("L1081", &output, r#"create_schema\("test_schema2"\)"#);
    check_match("L1082", &output, r#"create_schema\("public"\)"#);
    check_match(
        "L1083",
        &output,
        r#"create_enum\("test_schema.test_enum_in_test_schema""#,
    );
    check_match(
        "L1084",
        &output,
        r#"create_enum\("public.test_enum_in_public""#,
    );
    check_match(
        "L1085",
        &output,
        r#"create_table\("test_schema.test_table""#,
    );
    check_match("L1086", &output, r#"create_table\("public.authors""#);
    check_match(
        "L1087",
        &output,
        r#"add_foreign_key\("test_schema.test_table2", "test_schema.test_table""#,
    );
    check_match(
        "L1088",
        &output,
        r#"add_foreign_key\("public.authors", "public.author_addresses""#,
    );
    dump_schemas_teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_schema_dump_with_cross_schema_foreign_key() {
    if rails_skipped() {
        return;
    }
    let m = dump_schemas_setup().await;
    let output = dump_with(m.db(), DumpSchemas::All).await;
    check_match(
        "L1097",
        &output,
        r#"add_foreign_key\("test_schema.cross_schema_fk_table", "test_schema2.referenced_table""#,
    );
    check_match(
        "L1098",
        &output,
        r#"add_foreign_key\("test_schema.cross_schema_fk_table", "test_schema.test_schema2.referenced_table""#,
    );
    dump_schemas_teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__schema__test_dump_foreign_key_targeting_different_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    drop_all(&m, &["my_schema"]).await;
    m.apply(|s| {
        s.create_schema("my_schema");
        s.create_table("my_schema.trains", |t| {
            t.id();
            t.string("name").null();
        });
        s.create_table("wagons", |t| {
            t.id();
            t.integer("train_id").null();
        });
        s.add_foreign_key("wagons", "my_schema.trains");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    let output = m
        .db()
        .dump_schema(&DumpOptions::new().only(&["wagons"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    // loco-orm always writes the column; no other option follows.
    check_match(
        "L642",
        &output,
        r#"\s+s\.add_foreign_key\("wagons", "my_schema\.trains"\)\.column\("train_id"\);$"#,
    );
    m.execute("DROP TABLE IF EXISTS wagons").await.unwrap();
    m.execute("DROP SCHEMA IF EXISTS my_schema CASCADE")
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__schema__test_opclass_class_parsing_from_another_schema() {
    if rails_skipped() {
        return;
    }
    let m = trains().await;
    for sql in [
        "DROP SCHEMA IF EXISTS test_schema CASCADE",
        "DROP EXTENSION IF EXISTS pg_trgm CASCADE",
        "CREATE SCHEMA test_schema",
        "CREATE EXTENSION pg_trgm SCHEMA test_schema",
        "CREATE INDEX trains_position ON trains USING gin(position test_schema.gin_trgm_ops)",
    ] {
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    // `with_dump_schemas(:schema_search_path) { with_schema_search_path("public,test_schema") { .. } }`: the scratch
    // schema stands for `public`.
    let scratch = format!("mig_p{}", std::process::id());
    let db = with_path(&[&scratch, "test_schema"]).await;
    let output = db
        .dump_schema(
            &DumpOptions::new()
                .only(&["trains"])
                .schemas(DumpSchemas::SearchPath),
        )
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    check_match(
        "L723",
        &output,
        r#"\.opclass\("position", "gin_trgm_ops"\)"#,
    );
    drop_trains(&m).await;
    for sql in [
        "DROP EXTENSION IF EXISTS pg_trgm CASCADE",
        "DROP SCHEMA IF EXISTS test_schema CASCADE",
    ] {
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

#[tokio::test]
async fn adapters__postgresql__schema__test_raise_on_unquoted_schema_name() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    // `with_schema_search_path "$user,public"`: the path is SQL text, not names, so the `SET` is a syntax error.
    let got = Db::connect_with(ConnectOptions::new(&url).schema_search_path_sql("$user,public"))
        .await
        .err();
    check_raised(
        "L369",
        "ActiveRecord::StatementInvalid",
        got.as_ref().map(loco_orm::Error::label),
    );
}
