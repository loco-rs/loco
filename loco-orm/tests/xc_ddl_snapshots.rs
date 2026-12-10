//! Deferred audit XC (D1834): SQL snapshots on both dialects for the DDL added with the audit:
//! `t.serial` / `t.bigserial` / `t.smallserial` / `t.ltree`, and `remove_index` with a
//! schema-qualified index name (Rails `PostgreSQL::SchemaStatements#remove_index`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::Dialect;

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("xc_t", |t| {
            t.serial("a");
            t.bigserial("b");
            t.smallserial("c").null();
            t.ltree("d").null();
        });
    }
}

struct Drop(fn(&mut Schema));
impl Change for Drop {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn plan(change: impl Change + 'static, dialect: Dialect) -> Result<String> {
    let db = Db::connect("sqlite::memory:").await?;
    Ok(Migrator::new(&db, Migrations::new().add(1, "xc", change))
        .plan(Direction::Up, dialect)?
        .join(";"))
}

#[tokio::test]
async fn serial_and_ltree_columns() -> Result<()> {
    let pg = plan(Create, Dialect::Postgres).await?;
    for want in [
        r#""a" serial NOT NULL"#,
        r#""b" bigserial NOT NULL"#,
        r#""c" smallserial"#,
        r#""d" ltree"#,
    ] {
        assert!(pg.contains(want), "{want} in {pg}");
    }
    // SQLite has neither a serial nor an ltree type.
    assert!(plan(Create, Dialect::Sqlite).await.is_err());
    Ok(())
}

#[tokio::test]
async fn remove_index_with_a_schema_qualified_name() -> Result<()> {
    let table_schema = Drop(|s| {
        s.remove_index("s.things", "name").name("s.things_Index");
    });
    assert!(plan(table_schema, Dialect::Postgres)
        .await?
        .ends_with(r#"DROP INDEX "s"."things_Index""#));
    let schema_on_name_only = Drop(|s| {
        s.remove_index("things", "name").name("s.things_Index");
    });
    assert!(plan(schema_on_name_only, Dialect::Postgres)
        .await?
        .ends_with(r#"DROP INDEX "s"."things_Index""#));
    let mismatch = Drop(|s| {
        s.remove_index("t.things", "name").name("s.things_Index");
    });
    let err = plan(mismatch, Dialect::Postgres).await.unwrap_err();
    assert!(
        err.to_string()
            .contains("Index schema 's' does not match table schema 't'"),
        "{err}"
    );
    // An unqualified name is addressed in the table's schema, as before.
    let plain = Drop(|s| {
        s.remove_index("s.things", "name").name("things_Index");
    });
    assert!(plan(plain, Dialect::Postgres)
        .await?
        .ends_with(r#"DROP INDEX "s"."things_Index""#));
    Ok(())
}
