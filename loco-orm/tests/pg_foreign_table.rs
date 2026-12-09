//! Foreign tables (D934, bucket `pg-foreign-table`): Rails' `ForeignTableTest`. A `postgres_fdw`
//! server pointing back at the test database, a foreign table over `ft_professors`, read through
//! `foreign_tables()`, `foreign_table_exists()` and `data_source_exists()` and written through a
//! model with an explicit key. Needs `ORM_PG_URL` and a role that may `CREATE EXTENSION
//! postgres_fdw`; on SQLite there are no foreign tables, which is asserted instead.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

/// `ForeignProfessor`: no primary key.
#[model(table = "foreign_professors", key = none)]
pub struct ForeignProfessor {
    pub id: i32,
    pub name: String,
}

/// `ForeignProfessorWithPk`: the same table, `id` as its key.
#[model(table = "foreign_professors")]
pub struct ProfessorWithPk {
    pub id: Id<ProfessorWithPk>,
    pub name: String,
}

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run(db).await.unwrap();
}

/// The remote table, the server, the mapping and the foreign table of Rails' `setup`.
async fn setup(url: &str) -> Db {
    let db = Db::connect(url).await.unwrap();
    teardown(&db).await;
    let (creds, rest) = url.split_once("://").unwrap().1.split_once('@').unwrap();
    let (user, password) = creds.split_once(':').unwrap_or((creds, ""));
    let (host, dbname) = rest.split_once('/').unwrap();
    let host = host.split(':').next().unwrap();
    run(&db, "CREATE EXTENSION IF NOT EXISTS postgres_fdw").await;
    run(
        &db,
        &format!(
            "CREATE SERVER foreign_server FOREIGN DATA WRAPPER postgres_fdw \
             OPTIONS (host '{host}', dbname '{dbname}')"
        ),
    )
    .await;
    run(
        &db,
        &format!(
            "CREATE USER MAPPING FOR CURRENT_USER SERVER foreign_server \
             OPTIONS (user '{user}', password '{password}')"
        ),
    )
    .await;
    run(
        &db,
        "CREATE TABLE ft_professors (id integer PRIMARY KEY, name varchar NOT NULL)",
    )
    .await;
    run(&db, "INSERT INTO ft_professors VALUES (1, 'Nikola')").await;
    run(
        &db,
        "CREATE FOREIGN TABLE foreign_professors (id int, name character varying NOT NULL) \
         SERVER foreign_server OPTIONS (table_name 'ft_professors')",
    )
    .await;
    db
}

async fn teardown(db: &Db) {
    run(db, "DROP SERVER IF EXISTS foreign_server CASCADE").await;
    run(db, "DROP TABLE IF EXISTS ft_professors").await;
}

/// The connection to run against: PostgreSQL with the foreign table set up, or `None`.
async fn pg() -> Option<Db> {
    match std::env::var("ORM_PG_URL") {
        Ok(url) => Some(setup(&url).await),
        Err(_) => {
            eprintln!("pg_foreign_table: ORM_PG_URL is not set; the Postgres run is skipped");
            None
        }
    }
}

/// `test_table_exists`, `test_foreign_tables_are_valid_data_sources`, `test_foreign_tables`,
/// `test_foreign_table_exists`.
#[tokio::test]
async fn a_foreign_table_is_a_data_source_but_not_a_table() {
    let _guard = LOCK.lock().await;
    let sqlite = Db::connect("sqlite::memory:").await.unwrap();
    assert!(sqlite.schema().foreign_tables().await.unwrap().is_empty());
    assert!(!sqlite.schema().foreign_table_exists("x").await.unwrap());

    let Some(db) = pg().await else { return };
    let schema = db.schema();
    assert!(!schema.table_exists("foreign_professors").await.unwrap());
    assert!(schema
        .data_source_exists("foreign_professors")
        .await
        .unwrap());
    assert!(schema
        .data_sources()
        .await
        .unwrap()
        .contains(&"foreign_professors".to_owned()));
    assert_eq!(
        schema.foreign_tables().await.unwrap(),
        ["foreign_professors"]
    );
    assert!(schema
        .foreign_table_exists("foreign_professors")
        .await
        .unwrap());
    assert!(!schema
        .foreign_table_exists("nonexistingtable")
        .await
        .unwrap());
    assert!(!schema.foreign_table_exists("'").await.unwrap());
    // A real table is not a foreign one.
    assert!(!schema.foreign_table_exists("ft_professors").await.unwrap());
    teardown(&db).await;
}

/// `test_attribute_names`, `test_does_not_have_a_primary_key`, `test_attributes`.
#[tokio::test]
async fn a_foreign_table_reads_like_a_table() {
    let _guard = LOCK.lock().await;
    assert_eq!(ForeignProfessor::ATTRIBUTES, ["id", "name"]);
    assert!(!ForeignProfessor::COLUMNS.iter().any(|c| c.primary_key));
    let Some(db) = pg().await else { return };
    let columns = db.schema().columns("foreign_professors").await.unwrap();
    assert_eq!(
        columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["id", "name"]
    );
    let keyless = ForeignProfessor::query().all(&db).await.unwrap();
    assert_eq!((keyless[0].id, keyless[0].name.as_str()), (1, "Nikola"));
    let keyed = ProfessorWithPk::find(1, &db).await.unwrap();
    assert_eq!(keyed.name, "Nikola");
    teardown(&db).await;
}

/// `test_insert_record`, `test_update_record`, `test_delete_record`: a foreign table takes
/// writes through a model with an explicit key.
#[tokio::test]
async fn a_foreign_table_takes_writes() {
    let _guard = LOCK.lock().await;
    let Some(db) = pg().await else { return };
    let created = ProfessorWithPk::new()
        .id(Id::new(100))
        .name("Leonardo")
        .create(&db)
        .await
        .unwrap();
    let last = ProfessorWithPk::query().last(&db).await.unwrap().unwrap();
    assert_eq!((last.id, last.name.as_str()), (created.id, "Leonardo"));

    let professor = ProfessorWithPk::find(1, &db).await.unwrap();
    professor.change().name("Albert").update(&db).await.unwrap();
    assert_eq!(ProfessorWithPk::find(1, &db).await.unwrap().name, "Albert");

    let before = ProfessorWithPk::query().count(&db).await.unwrap();
    ProfessorWithPk::find(1, &db)
        .await
        .unwrap()
        .delete(&db)
        .await
        .unwrap();
    assert_eq!(
        ProfessorWithPk::query().count(&db).await.unwrap(),
        before - 1
    );
    teardown(&db).await;
}
