//! Foreign tables (SA, D954): Rails' `ForeignTableTest` (`adapters/postgresql/foreign_table_test.rb`).
//! A `postgres_fdw` foreign table over a table of the same database reads as a data source but
//! not as a table; a model over it reads, inserts, updates and deletes (it declares its own key,
//! as the remote side has none). PostgreSQL runs when `ORM_PG_URL` is set; SQLite has no foreign
//! tables, so reflection answers empty and `false`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

/// `ForeignProfessor`: no key declared, as Rails reports `primary_key` nil.
#[model(table_name = "foreign_professors", primary_key = none)]
pub struct ForeignProfessor {
    pub id: i32,
    pub name: String,
}

/// `ForeignProfessorWithPk`: `self.primary_key = "id"`.
#[model(table_name = "foreign_professors")]
pub struct ForeignProfessorWithPk {
    #[primary_key]
    pub id: i32,
    pub name: String,
}

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let schema = db.schema();
    assert!(schema.foreign_tables().await.unwrap().is_empty());
    assert!(!schema
        .foreign_table_exists("foreign_professors")
        .await
        .unwrap());
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("pg_foreign_table: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    let dbname = raw::query::<(String,)>("SELECT current_database()::text")
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
    // The wrapper dials the same server back: its socket directory and port, not libpq defaults.
    let socket = raw::query::<(String,)>("SHOW unix_socket_directories")
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
    let socket = socket.split(',').next().unwrap().trim().to_owned();
    let port = raw::query::<(String,)>("SHOW port")
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
    for sql in [
        "DROP SERVER IF EXISTS foreign_server CASCADE",
        "DROP TABLE IF EXISTS professors",
    ] {
        exec(&db, sql).await;
    }
    exec(
        &db,
        "CREATE TABLE professors (id serial PRIMARY KEY, name varchar NOT NULL)",
    )
    .await;
    exec(&db, "INSERT INTO professors (name) VALUES ('Nicola')").await;
    exec(&db, "CREATE EXTENSION IF NOT EXISTS postgres_fdw").await;
    exec(
        &db,
        &format!(
            "CREATE SERVER foreign_server FOREIGN DATA WRAPPER postgres_fdw OPTIONS (host '{socket}', port '{port}', dbname '{dbname}')"
        ),
    )
    .await;
    exec(
        &db,
        "CREATE USER MAPPING FOR CURRENT_USER SERVER foreign_server",
    )
    .await;
    exec(
        &db,
        "CREATE FOREIGN TABLE foreign_professors (id int, name character varying NOT NULL) \
         SERVER foreign_server OPTIONS (table_name 'professors')",
    )
    .await;

    let schema = db.schema();
    // test_table_exists: a foreign table is not a table.
    assert!(!schema.table_exists("foreign_professors").await.unwrap());
    // test_foreign_tables_are_valid_data_sources
    assert!(schema
        .data_source_exists("foreign_professors")
        .await
        .unwrap());
    assert!(schema
        .data_sources()
        .await
        .unwrap()
        .contains(&"foreign_professors".to_owned()));
    // test_foreign_tables / test_foreign_table_exists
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
    assert!(!schema
        .tables()
        .await
        .unwrap()
        .contains(&"foreign_professors".to_owned()));

    // test_attribute_names / test_does_not_have_a_primary_key
    assert_eq!(ForeignProfessor::ATTRIBUTES, ["id", "name"]);
    assert!(ForeignProfessor::COLUMNS.iter().all(|c| !c.primary_key));
    let cols = schema.columns("foreign_professors").await.unwrap();
    assert_eq!(
        cols.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["id", "name"]
    );

    // test_attributes
    let nicola = ForeignProfessorWithPk::first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(nicola.name, "Nicola");
    let found = ForeignProfessorWithPk::find(nicola.id)
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found.name, "Nicola");

    // test_insert_record: an explicit id, the remote default is not reachable through the wrapper
    ForeignProfessorWithPk::new()
        .set(ForeignProfessorWithPk::id, 100)
        .set(ForeignProfessorWithPk::name, "Leonardo")
        .create()
        .on(&db)
        .await
        .unwrap();
    let last = ForeignProfessorWithPk::last()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(last.name, "Leonardo");

    // test_update_record
    let updated = nicola
        .clone()
        .change()
        .set(ForeignProfessorWithPk::name, "Albert")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(updated.name, "Albert");
    assert_eq!(updated.reload().on(&db).await.unwrap().name, "Albert");

    // test_delete_record
    let before = ForeignProfessor::count().on(&db).await.unwrap();
    updated.destroy().on(&db).await.unwrap();
    assert_eq!(ForeignProfessor::count().on(&db).await.unwrap(), before - 1);

    exec(&db, "DROP SERVER IF EXISTS foreign_server CASCADE").await;
    exec(&db, "DROP EXTENSION IF EXISTS postgres_fdw CASCADE").await;
    exec(&db, "DROP TABLE professors").await;
    assert!(schema.foreign_tables().await.unwrap().is_empty());
}
