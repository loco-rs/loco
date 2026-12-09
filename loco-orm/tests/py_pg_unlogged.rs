//! `CREATE UNLOGGED TABLE` and temporary tables (unit PY, D670): Rails
//! `adapters/postgresql/create_unlogged_tables_test.rb`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::{Migrations, Migrator, TableNames};
use loco_orm::prelude::*;
use loco_orm::raw;

const VERSION: &str = "20240201000000";

async fn run(db: &Db, names: TableNames, version: i64, f: F) {
    raw::execute(&format!(
        "DELETE FROM schema_migrations WHERE version = '{version}'"
    ))
    .run(db)
    .await
    .ok();
    Migrator::new(
        db,
        Migrations::new()
            .add(version, "things", f)
            .table_names(&names),
    )
    .up()
    .await
    .unwrap();
}

async fn persistence(db: &Db) -> String {
    raw::query::<(String,)>(
        "SELECT relpersistence::text FROM pg_class WHERE relname = 'things' AND relnamespace IN \
         (SELECT oid FROM pg_namespace WHERE nspname = 'public' OR nspname LIKE 'pg_temp%')",
    )
    .one(db)
    .await
    .unwrap()
    .0
}

async fn drop_things(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS things")
        .run(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn unlogged_tables_on_postgres() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        return;
    };
    // One connection: a temporary table lives with its session.
    let db = Db::connect(&url).await.unwrap();
    let _ = VERSION;

    // test_logged_by_default
    drop_things(&db).await;
    run(
        &db,
        TableNames::default(),
        20_240_201_000_001,
        F(|s| {
            s.create_table("things", |t| {
                t.id();
            })
        }),
    )
    .await;
    assert_eq!(persistence(&db).await, "p");

    // test_unlogged_in_test_environment_when_unlogged_setting_enabled
    drop_things(&db).await;
    run(
        &db,
        TableNames::default().unlogged_tables(true),
        20_240_201_000_002,
        F(|s| {
            s.create_table("things", |t| {
                t.id();
            })
        }),
    )
    .await;
    assert_eq!(persistence(&db).await, "u");

    // test_not_changed_in_change_table: the setting is on, the table stays logged.
    drop_things(&db).await;
    run(
        &db,
        TableNames::default(),
        20_240_201_000_003,
        F(|s| {
            s.create_table("things", |t| {
                t.id();
            })
        }),
    )
    .await;
    run(
        &db,
        TableNames::default().unlogged_tables(true),
        20_240_201_000_004,
        F(|s| {
            s.change_table("things", |t| {
                t.string("name");
            });
        }),
    )
    .await;
    assert_eq!(persistence(&db).await, "p");

    // test_gracefully_handles_temporary_tables: never `TEMPORARY UNLOGGED`, even with the
    // setting on.
    drop_things(&db).await;
    run(
        &db,
        TableNames::default().unlogged_tables(true),
        20_240_201_000_005,
        F(|s| {
            s.create_table("things", |t| {
                t.id();
                t.temporary();
            })
        }),
    )
    .await;
    assert_eq!(persistence(&db).await, "t");
    drop_things(&db).await;
}
