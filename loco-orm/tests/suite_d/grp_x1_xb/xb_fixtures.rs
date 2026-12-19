//! Rails `virtual_column_test#test_build_fixture_sql` (sqlite3 and postgresql, unit XB, D1833):
//! `create_fixtures(:virtual_columns)` loads two rows into a table that has a generated column,
//! the generated column is left to the database, and a fixture that names it is refused.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

use super::common;

#[model(table_name = "xb_fx_virtual_columns")]
pub struct VirtualColumn {
    pub id: Id<VirtualColumn>,
    pub name: Option<String>,
    #[column(generated)]
    pub upper_name: Option<String>,
}

async fn schema(db: &Db) -> Result<()> {
    raw::execute("DROP TABLE IF EXISTS xb_fx_virtual_columns")
        .run()
        .on(db)
        .await?;
    let ddl = match db.dialect() {
        Dialect::Sqlite => {
            "CREATE TABLE xb_fx_virtual_columns (id INTEGER PRIMARY KEY, name text, \
             upper_name text GENERATED ALWAYS AS (UPPER(name)) VIRTUAL)"
        }
        _ => {
            "CREATE TABLE xb_fx_virtual_columns (id bigint PRIMARY KEY, name text, \
             upper_name text GENERATED ALWAYS AS (UPPER(name)) STORED)"
        }
    };
    raw::execute(ddl).run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn build_fixture_sql_leaves_the_generated_column_to_the_database() -> Result<()> {
    for db in common::dbs("xb_fx_build_fixture_sql").await {
        schema(&db).await?;
        let fx = Fixtures::new()
            .table::<VirtualColumn>("one:\n  name: hello\n\ntwo:\n  name: world\n")?;
        fx.load().on(&db).await?;
        assert_eq!(VirtualColumn::count().on(&db).await?, 2);
        let one: VirtualColumn = fx.get("one").on(&db).await?;
        let two: VirtualColumn = fx.get("two").on(&db).await?;
        assert_eq!(one.upper_name.as_deref(), Some("HELLO"));
        assert_eq!(two.upper_name.as_deref(), Some("WORLD"));
        // Loading again replaces the rows; the generated value follows the new name.
        let fx = Fixtures::new().table::<VirtualColumn>("one:\n  name: again\n")?;
        fx.clear().on(&db).await?;
        fx.load().on(&db).await?;
        let one: VirtualColumn = fx.get("one").on(&db).await?;
        assert_eq!(one.upper_name.as_deref(), Some("AGAIN"));
    }
    Ok(())
}

#[tokio::test]
async fn a_fixture_that_writes_a_generated_column_is_an_error() -> Result<()> {
    for db in common::dbs("xb_fx_write_generated").await {
        schema(&db).await?;
        let loaded = match Fixtures::new()
            .table::<VirtualColumn>("one:\n  name: hello\n  upper_name: HAND WRITTEN\n")
        {
            Ok(fx) => fx.load().on(&db).await,
            Err(e) => Err(e),
        };
        assert!(loaded.is_err(), "the generated column is read-only");
        assert_eq!(VirtualColumn::count().on(&db).await?, 0);
    }
    Ok(())
}
