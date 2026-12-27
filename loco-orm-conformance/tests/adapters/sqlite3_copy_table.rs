//! `adapters/sqlite3/copy_table_test.rb` (unit XB, D2138): `copy_table(from, to, options)` is
//! `schema().copy_table(from, to, &CopyTable)`. Rails' private adapter method is a public method of
//! the schema reader here. The test's tables are made on the scratch database the way Rails'
//! schema makes them. SQLite only (`rails_skipped`).
use loco_orm::migrate::CopyTable;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

async fn setup() -> Mig {
    let m = Mig::new().await;
    for sql in [
        "CREATE TABLE customers (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, name varchar, balance integer DEFAULT 0, address_street varchar, address_city varchar, address_country varchar, gps_location varchar)",
        "INSERT INTO customers (id, name, balance) VALUES (1, 'David', 50), (2, 'Zaphod', 50), (3, 'Barney Gumble', 1), (4, 'Mary', 1)",
        "CREATE TABLE comments (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, post_id integer NOT NULL, body text NOT NULL, type varchar)",
        "CREATE TABLE developers_projects (developer_id integer NOT NULL, project_id integer NOT NULL, joined_on date, access_level integer DEFAULT 1)",
        "CREATE TABLE goofy_string_id (id varchar NOT NULL, info varchar)",
        "CREATE TABLE owners (owner_id integer PRIMARY KEY AUTOINCREMENT NOT NULL, name varchar)",
        "CREATE TABLE binaries (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, name varchar, data blob, short_data blob(2048), blob_data blob)",
    ] {
        m.execute(sql).await.unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    m
}

/// `copy_table(from, to, { temporary: true }.merge(options))`.
async fn copy(m: &Mig, from: &str, to: &str, options: CopyTable) -> loco_orm::Result<()> {
    m.db()
        .schema()
        .copy_table(from, to, &options.temporary())
        .await
}

async fn row_count(m: &Mig, table: &str) -> i64 {
    loco_orm::raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
        .first()
        .on(m.db())
        .await
        .unwrap()
        .unwrap()
        .0
}

async fn column_names(m: &Mig, table: &str) -> Vec<String> {
    m.db()
        .schema()
        .columns(table)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(&m, "customers", "customers2", CopyTable::default()).await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "customers2").await);
    check("L19", &column_names(&m, "customers2").await);
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_with_column_with_default() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    let done = copy(
        &m,
        "comments",
        "comments_with_default",
        CopyTable::default(),
    )
    .await;
    check_holds("L13#0", done.is_ok());
    check("L14#0", &row_count(&m, "comments_with_default").await);
    m.apply(|s| {
        s.add_column("comments_with_default", "options", |c| {
            c.json().null().default(serde_json::json!({}));
        });
    })
    .await
    .unwrap();
    let done = copy(
        &m,
        "comments_with_default",
        "comments_with_default2",
        CopyTable::default(),
    )
    .await;
    check_holds("L13#1", done.is_ok());
    check("L14#1", &row_count(&m, "comments_with_default2").await);
    let column = m
        .db()
        .schema()
        .columns("comments_with_default2")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "options")
        .unwrap();
    check("L30", &column.default_text().map(str::to_owned));
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_renaming_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(
        &m,
        "customers",
        "customers2",
        CopyTable::default().rename("name", "person_name"),
    )
    .await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "customers2").await);
    let values: Vec<String> =
        loco_orm::raw::query::<(Option<String>,)>("SELECT person_name FROM customers2 ORDER BY id")
            .all()
            .on(m.db())
            .await
            .unwrap()
            .into_iter()
            .filter_map(|r| r.0)
            .collect();
    check("L39", &values);
    check("L40", &!values.is_empty());
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_allows_to_pass_options_to_create_table() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    m.execute("CREATE TABLE blocker_table (id integer PRIMARY KEY)")
        .await
        .unwrap();
    let done = copy(
        &m,
        "customers",
        "blocker_table",
        CopyTable::default().force(),
    )
    .await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "blocker_table").await);
    check("L19", &column_names(&m, "blocker_table").await);
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_with_index() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(&m, "comments", "comments_with_index", CopyTable::default()).await;
    check_holds("L13#0", done.is_ok());
    check("L14#0", &row_count(&m, "comments_with_index").await);
    m.execute("CREATE INDEX index_comments_with_index_on_post_id_and_type ON comments_with_index (post_id, type)")
        .await
        .unwrap();
    let done = copy(
        &m,
        "comments_with_index",
        "comments_with_index2",
        CopyTable::default(),
    )
    .await;
    check_holds("L13#1", done.is_ok());
    check("L14#1", &row_count(&m, "comments_with_index2").await);
    // `@connection.indexes(table).delete(:name)`: deleting the element `:name` from a list of index
    // definitions finds none.
    check("L53", &index_named_name(&m, "comments_with_index").await);
    check("L54", &index_named_name(&m, "comments_with_index2").await);
}

async fn index_named_name(m: &Mig, table: &str) -> Option<String> {
    m.db()
        .schema()
        .indexes(table)
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.name == ":name")
        .map(|i| i.name)
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_without_primary_key() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(
        &m,
        "developers_projects",
        "programmers_projects",
        CopyTable::default(),
    )
    .await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "programmers_projects").await);
    let key = m
        .db()
        .schema()
        .primary_key("programmers_projects")
        .await
        .unwrap();
    check("L61", &key.into_iter().next());
}

async fn id_column(m: &Mig, table: &str) -> loco_orm::reflect::DbColumn {
    m.db().schema().column(table, "id").await.unwrap().unwrap()
}

fn rails_type(sql_type: &str) -> Value {
    json!({ "__sym": if sql_type.starts_with("varchar") { "string" } else { sql_type } })
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_with_id_col_that_is_not_primary_key() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(
        &m,
        "goofy_string_id",
        "goofy_string_id2",
        CopyTable::default(),
    )
    .await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "goofy_string_id2").await);
    let original = id_column(&m, "goofy_string_id").await;
    let copied = id_column(&m, "goofy_string_id2").await;
    check("L69", &rails_type(&copied.sql_type));
    check("L70", &copied.sql_type);
    check("L71", &original.limit);
    check("L72", &copied.limit);
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_with_unconventional_primary_key() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(&m, "owners", "owners_unconventional", CopyTable::default()).await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "owners_unconventional").await);
    let key = m
        .db()
        .schema()
        .primary_key("owners_unconventional")
        .await
        .unwrap();
    check("L80", &key.into_iter().next());
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_with_binary_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let done = copy(&m, "binaries", "binaries2", CopyTable::default()).await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "binaries2").await);
    check("L19", &column_names(&m, "binaries2").await);
}

#[tokio::test]
async fn adapters__sqlite3__copy_table__test_copy_table_with_virtual_column() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    m.execute("CREATE TABLE virtual_columns (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, name varchar, upper_name varchar GENERATED ALWAYS AS (UPPER(name)) STORED)")
        .await
        .unwrap();
    let done = copy(
        &m,
        "virtual_columns",
        "virtual_columns2",
        CopyTable::default(),
    )
    .await;
    check_holds("L13", done.is_ok());
    check("L14", &row_count(&m, "virtual_columns2").await);
    let column = m
        .db()
        .schema()
        .column("virtual_columns2", "upper_name")
        .await
        .unwrap()
        .unwrap();
    check(
        "L96",
        &(column.generated.is_some() && !column.generated_virtual),
    );
    check("L97", &rails_type(&column.sql_type));
    check("L98", &column.generated);
}
