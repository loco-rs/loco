//! PARTIAL rows from the deferred audit: serial columns with collided / long sequence names,
//! the reflected `ltree` column, and `citext` added to an existing table.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::{PgKind, Reflect};

async fn pg() -> Option<Db> {
    // The process schema, not `pg_test_url`: this test creates an extension (see `pg_test_url`).
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ea_pg_partial_rows: ORM_PG_URL is not set; skipped");
        return None;
    };
    Some(Db::connect(&url).await.unwrap())
}

#[tokio::test]
async fn serial_columns_with_collided_and_long_sequence_names() -> Result<()> {
    let Some(db) = pg().await else { return Ok(()) };
    let long = "long_table_name_to_test_sequence_name_detection_for_serial_cols";
    for t in ["ea_foo", "ea_foo_bar", long] {
        raw::execute(&format!("DROP TABLE IF EXISTS \"{t}\""))
            .run()
            .on(&db)
            .await?;
    }
    raw::execute("CREATE TABLE ea_foo_bar (baz_id serial)")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE ea_foo (bar_id serial, bar_baz_id bigserial)")
        .run()
        .on(&db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE \"{long}\" (seq serial, bigseq bigserial)"
    ))
    .run()
    .on(&db)
    .await?;
    for (table, want) in [
        (
            "ea_foo",
            vec![("bar_id", "integer"), ("bar_baz_id", "bigint")],
        ),
        (long, vec![("seq", "integer"), ("bigseq", "bigint")]),
    ] {
        let t = db.schema().table(table).await?.unwrap();
        assert_eq!(t.columns.len(), want.len(), "{table}");
        for (c, (name, ty)) in t.columns.iter().zip(want) {
            assert_eq!(c.name, name);
            assert_eq!(c.sql_type, ty, "{table}.{name}");
            assert!(c.serial, "{table}.{name} is serial");
        }
    }
    for t in ["ea_foo", "ea_foo_bar", long] {
        raw::execute(&format!("DROP TABLE \"{t}\""))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn ltree_column_reflection_and_citext_added_later() -> Result<()> {
    let Some(db) = pg().await else { return Ok(()) };
    raw::execute("CREATE EXTENSION IF NOT EXISTS ltree")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE EXTENSION IF NOT EXISTS citext")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE IF EXISTS ea_ltrees")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE ea_ltrees (path ltree)")
        .run()
        .on(&db)
        .await?;
    let t = db.schema().table("ea_ltrees").await?.unwrap();
    let c = &t.columns[0];
    assert_eq!(c.sql_type, "ltree");
    assert!(!c.array);

    raw::execute("ALTER TABLE ea_ltrees ADD COLUMN username citext")
        .run()
        .on(&db)
        .await?;
    let t = db.schema().table("ea_ltrees").await?.unwrap();
    let u = t.columns.iter().find(|c| c.name == "username").unwrap();
    assert_eq!(u.pg_kind(), Some(PgKind::Citext));
    raw::execute("DROP TABLE ea_ltrees").run().on(&db).await?;
    Ok(())
}
