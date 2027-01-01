//! `Migrator::load_schema`: Rails `db:schema:load`. The database is emptied, built from the
//! schema function, and every migration is recorded as applied. Both dialects.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::common;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::Db;

struct Authors;
impl Change for Authors {
    fn change(&self, s: &mut Schema) {
        s.create_table("ls_authors", |t| {
            t.id();
            t.string("name");
        });
    }
}

struct Books;
impl Change for Books {
    fn change(&self, s: &mut Schema) {
        s.create_table("ls_books", |t| {
            t.id();
            t.string("title");
        });
    }
}

/// What a schema dump of the two migrations writes.
fn schema(s: &mut Schema) {
    s.create_table("ls_authors", |t| {
        t.id();
        t.string("name");
    });
    s.create_table("ls_books", |t| {
        t.id();
        t.string("title");
    });
}

fn migrations() -> Migrations {
    Migrations::new()
        .add(20_240_101_000_000, "create_authors", Authors)
        .add(20_240_102_000_000, "create_books", Books)
}

async fn count(db: &Db, table: &str) -> Option<i64> {
    raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
        .one()
        .on(db)
        .await
        .ok()
        .map(|r| r.0)
}

async fn loads_the_schema_and_records_every_migration(db: Db) {
    raw::execute("DROP TABLE IF EXISTS ls_stale")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE ls_stale (a INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let migrator = Migrator::new(&db, migrations());
    let ran = migrator.load_schema(schema).await.unwrap();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].version, 20_240_102_000_000);

    // Built from the schema; what was there before is gone.
    assert_eq!(count(&db, "ls_authors").await, Some(0));
    assert_eq!(count(&db, "ls_books").await, Some(0));
    assert_eq!(count(&db, "ls_stale").await, None);

    // Nothing pending, and each migration has its own name in the ledger.
    let status = migrator.status().await.unwrap();
    assert_eq!(status.len(), 2);
    assert!(status.iter().all(|s| s.applied_at.is_some()), "{status:?}");
    assert!(migrator.up().await.unwrap().is_empty());
    let names: Vec<(String,)> = raw::query("SELECT name FROM schema_migrations ORDER BY version")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        names.into_iter().map(|r| r.0).collect::<Vec<_>>(),
        ["create_authors", "create_books"]
    );

    // A rollback runs the real migration's down.
    migrator.down(1).await.unwrap();
    assert_eq!(count(&db, "ls_books").await, None);
    assert_eq!(count(&db, "ls_authors").await, Some(0));

    // Loading again over a migrated database starts from scratch.
    migrator.up().await.unwrap();
    migrator.load_schema(schema).await.unwrap();
    assert_eq!(
        migrator.current_version().await.unwrap(),
        Some(20_240_102_000_000)
    );
}

async fn loads_without_migrations(db: Db) {
    let migrator = Migrator::new(&db, Migrations::new());
    migrator.load_schema(schema).await.unwrap();
    assert_eq!(count(&db, "ls_books").await, Some(0));
}

#[tokio::test]
async fn sqlite_loads_the_schema_and_records_every_migration() {
    loads_the_schema_and_records_every_migration(common::sqlite().await).await;
}

#[tokio::test]
async fn sqlite_loads_without_migrations() {
    loads_without_migrations(common::sqlite().await).await;
}

#[tokio::test]
async fn pg_loads_the_schema_and_records_every_migration() {
    if let Some(db) = common::pg("st_ls1").await {
        loads_the_schema_and_records_every_migration(db).await;
    }
}

#[tokio::test]
async fn pg_loads_without_migrations() {
    if let Some(db) = common::pg("st_ls2").await {
        loads_without_migrations(db).await;
    }
}

/// PostgreSQL drops and builds in one transaction: a schema that fails changes nothing.
#[tokio::test]
async fn pg_keeps_the_database_when_the_schema_fails() {
    let Some(db) = common::pg("st_ls3").await else {
        return;
    };
    let migrator = Migrator::new(&db, migrations());
    migrator.up().await.unwrap();
    raw::execute("INSERT INTO ls_books (title) VALUES ('kept')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let failed = migrator
        .load_schema(|s| {
            s.create_table("ls_half", |t| {
                t.id();
            });
            s.execute("CREATE TABLE ls_wrong (a no_such_type)");
        })
        .await;
    assert!(failed.is_err());
    assert_eq!(count(&db, "ls_books").await, Some(1));
    assert_eq!(count(&db, "ls_half").await, None);
    assert!(migrator.up().await.unwrap().is_empty());
    migrator.load_schema(schema).await.unwrap();
    assert_eq!(count(&db, "ls_books").await, Some(0));
}
