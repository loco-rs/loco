//! Foreign tables (unit BK, `deferred(pg-foreign-table)`): `Schema::foreign_tables`,
//! `foreign_table_exists` and foreign tables as data sources, plus a model over one. Rails'
//! `ForeignTableTest`. PostgreSQL only: runs when `ORM_PG_URL` is set and `file_fdw` can be
//! created (a superuser; the fixture uses `file_fdw`, because `postgres_fdw` is not loadable everywhere, so
//! the write rows (`test_insert_record` and friends) are not run: a file table is read-only); on SQLite the answers are empty / false.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bk_foreign_professors")]
pub struct ForeignProfessor {
    pub id: i64,
    pub name: String,
}

#[tokio::test]
async fn sqlite_has_no_foreign_tables() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    assert!(db.schema().foreign_tables().await?.is_empty());
    assert!(!db.schema().foreign_table_exists("anything").await?);
    Ok(())
}

#[tokio::test]
async fn postgres_foreign_tables() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("bk_foreign_tables: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let csv = scratch::path("bk_foreign_professors.csv");
    std::fs::write(&csv, "1,Nicola\n").unwrap();
    for sql in [
        "DROP SERVER IF EXISTS bk_foreign_server CASCADE".to_owned(),
        "CREATE EXTENSION IF NOT EXISTS file_fdw".to_owned(),
        "CREATE SERVER bk_foreign_server FOREIGN DATA WRAPPER file_fdw".to_owned(),
        format!(
            "CREATE FOREIGN TABLE bk_foreign_professors (id bigint, name varchar NOT NULL) \
             SERVER bk_foreign_server OPTIONS (filename '{}', format 'csv')",
            csv.display()
        ),
        "CREATE TABLE IF NOT EXISTS bk_professors (id bigint PRIMARY KEY)".to_owned(),
    ] {
        raw::execute(&sql).run().on(&db).await?;
    }
    let s = db.schema();
    // test_table_exists: a foreign table is not a table.
    assert!(!s.table_exists("bk_foreign_professors").await?);
    // test_foreign_tables_are_valid_data_sources
    assert!(s.data_source_exists("bk_foreign_professors").await?);
    assert!(s
        .data_sources()
        .await?
        .contains(&"bk_foreign_professors".to_owned()));
    // test_foreign_tables
    assert_eq!(s.foreign_tables().await?, ["bk_foreign_professors"]);
    // test_foreign_table_exists
    assert!(s.foreign_table_exists("bk_foreign_professors").await?);
    assert!(!s.foreign_table_exists("nonexistingtable").await?);
    assert!(!s.foreign_table_exists("'").await?);
    assert!(!s.foreign_table_exists("bk_professors").await?);
    // test_attribute_names
    let cols: Vec<String> = s
        .columns("bk_foreign_professors")
        .await?
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(cols, ["id", "name"]);
    // test_attributes: a model over the foreign table reads it.
    assert_eq!(ForeignProfessor::find(1).on(&db).await?.name, "Nicola");
    raw::execute("DROP SERVER bk_foreign_server CASCADE")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE bk_professors")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP EXTENSION IF EXISTS file_fdw")
        .run()
        .on(&db)
        .await?;
    std::fs::remove_file(csv).ok();
    Ok(())
}
