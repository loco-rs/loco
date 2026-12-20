//! Enum type DDL (SA, D955): Rails `create_enum`, `drop_enum` (with `if_exists`), schema-qualified
//! enum types, and reversible `create_enum` / `drop_enum` / `rename_enum_value`
//! (`adapters/postgresql/enum_test.rb`, `invertible_migration_test.rb`). PostgreSQL runs when
//! `ORM_PG_URL` is set; SQLite has no enum types, so the same migrations send nothing.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn up(db: &Db, version: i64, f: fn(&mut Schema)) -> Result<()> {
    Migrator::new(db, Migrations::new().add(version, "step", Step(f)))
        .up()
        .await
        .map(|_| ())
}

async fn exec(db: &Db, sql: &str) {
    let _ = raw::execute(sql).run().on(db).await;
}

async fn enum_types(db: &Db) -> Vec<(String, Vec<String>)> {
    db.schema()
        .enums()
        .await
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.values))
        .collect()
}

fn pair(name: &str, values: &[&str]) -> (String, Vec<String>) {
    (
        name.to_owned(),
        values.iter().map(|v| (*v).to_owned()).collect(),
    )
}

/// `CreateEnumMigration`, `DropEnumMigration`, `RenameEnumValueMigration`.
fn create_enum_migration(s: &mut Schema) {
    s.create_enum("color", ["blue", "green"]);
    s.create_table("enums", |t| {
        t.id();
        t.enum_native("best_color", "color").default("blue");
    });
}
fn drop_enum_migration(s: &mut Schema) {
    s.drop_enum_if_exists("color", ["blue", "green"]);
}
fn rename_enum_value_migration(s: &mut Schema) {
    s.rename_enum_value("color", "blue", "red");
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    up(&db, 1, |s| s.create_enum("color", ["blue", "green"]))
        .await
        .unwrap();
    up(&db, 2, drop_enum_migration).await.unwrap();
    assert!(enum_types(&db).await.is_empty());
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("pg_enum_ddl: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS enums",
        "DROP TABLE IF EXISTS test_schema.postgresql_enums_in_other_schema",
        "DROP SCHEMA IF EXISTS test_schema CASCADE",
        "DROP TYPE IF EXISTS color",
        "DROP TYPE IF EXISTS unused",
        "DELETE FROM schema_migrations",
    ] {
        exec(&db, sql).await;
    }

    // test_drop_enum: an empty enum, dropped; again with if_exists; again without is an error.
    up(&db, 1, |s| s.create_enum("unused", Vec::<String>::new()))
        .await
        .unwrap();
    assert!(enum_types(&db).await.contains(&pair("unused", &[])));
    up(&db, 2, |s| s.drop_enum("unused", Vec::<String>::new()))
        .await
        .unwrap();
    up(&db, 3, |s| {
        s.drop_enum_if_exists("unused", Vec::<String>::new());
    })
    .await
    .unwrap();
    assert!(up(&db, 4, |s| s.drop_enum("unused", Vec::<String>::new()))
        .await
        .is_err());
    exec(&db, "DELETE FROM schema_migrations").await;

    // test_enum_type_explicit_schema: a table in another schema holds a column of that
    // schema's enum; both drop again.
    up(&db, 5, |s| {
        s.create_schema("test_schema");
        s.create_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
        s.create_table("test_schema.postgresql_enums_in_other_schema", |t| {
            t.id();
            t.enum_native("current_mood", "test_schema.mood_in_other_schema");
        });
    })
    .await
    .unwrap();
    assert!(db
        .schema()
        .table_exists("test_schema.postgresql_enums_in_other_schema")
        .await
        .unwrap());
    up(&db, 6, |s| {
        s.drop_table("test_schema.postgresql_enums_in_other_schema");
        s.drop_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
    })
    .await
    .unwrap();
    exec(&db, "DROP SCHEMA IF EXISTS test_schema CASCADE").await;
    exec(&db, "DELETE FROM schema_migrations").await;

    // test_enum_type_scoped_to_schemas: an unqualified enum made while another schema is
    // current belongs to it, and a table there uses it with a default and NOT NULL.
    exec(&db, "CREATE SCHEMA test_schema").await;
    let scoped = Db::connect(&format!("{url}?options=-csearch_path%3Dtest_schema"))
        .await
        .unwrap();
    up(&scoped, 7, |s| {
        s.create_enum("mood_in_other_schema", ["sad", "ok", "happy"]);
        s.create_table("postgresql_enums_in_other_schema", |t| {
            t.id();
            t.enum_native("current_mood", "mood_in_other_schema")
                .default("happy");
        });
    })
    .await
    .unwrap();
    assert!(scoped
        .schema()
        .table_exists("postgresql_enums_in_other_schema")
        .await
        .unwrap());
    assert_eq!(
        enum_types(&scoped).await,
        [pair("mood_in_other_schema", &["sad", "ok", "happy"])]
    );
    exec(&db, "DROP SCHEMA IF EXISTS test_schema CASCADE").await;
    exec(&db, "DELETE FROM schema_migrations").await;

    // test_migrate_revert_create_enum
    let versioned = |m: Migrations| Migrator::new(&db, m);
    versioned(Migrations::new().add(10, "create", Step(create_enum_migration)))
        .up()
        .await
        .unwrap();
    assert!(db
        .schema()
        .column_exists("enums", "best_color")
        .await
        .unwrap());
    assert_eq!(enum_types(&db).await, [pair("color", &["blue", "green"])]);
    versioned(Migrations::new().add(10, "create", Step(create_enum_migration)))
        .down(1)
        .await
        .unwrap();
    assert!(!db.schema().table_exists("enums").await.unwrap());
    assert!(enum_types(&db).await.is_empty());

    // test_migrate_revert_drop_enum: up drops nothing that is absent, down creates it.
    let drop = || Migrations::new().add(11, "drop", Step(drop_enum_migration));
    versioned(drop()).up().await.unwrap();
    assert!(enum_types(&db).await.is_empty());
    versioned(drop()).down(1).await.unwrap();
    assert_eq!(enum_types(&db).await, [pair("color", &["blue", "green"])]);
    exec(&db, "DROP TYPE color").await;
    exec(&db, "DELETE FROM schema_migrations").await;

    // test_migrate_revert_rename_enum_value
    up(&db, 12, |s| s.create_enum("color", ["blue", "green"]))
        .await
        .unwrap();
    let rename = || Migrations::new().add(13, "rename", Step(rename_enum_value_migration));
    versioned(rename()).up().await.unwrap();
    assert_eq!(enum_types(&db).await, [pair("color", &["red", "green"])]);
    versioned(rename()).down(1).await.unwrap();
    assert_eq!(enum_types(&db).await, [pair("color", &["blue", "green"])]);
    exec(&db, "DROP TYPE color").await;
    exec(&db, "DELETE FROM schema_migrations").await;
}
