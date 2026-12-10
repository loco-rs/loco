//! Unit XA (D1832): `SchemaMigration`, a ledger of text versions that a caller creates and
//! writes on any executor (a transaction included), and SQLite's `remove_column` keeping an
//! index on the columns that are left (Rails' `copy_table_indexes`). Behaviour on SQLite always
//! and PostgreSQL when `ORM_PG_URL` is set; `docs/guide/querying.md` §514 is `guide_xa_page`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator, SchemaMigration};
use loco_orm::reflect::Reflect;
use loco_orm::Dialect;

#[tokio::test]
async fn schema_migration_text_versions_roll_back_with_the_transaction() {
    for db in common::dbs("xa_ledger").await {
        let ledger = SchemaMigration::new().table("xa_schema_migrations");
        ledger.drop_table(&db).await.unwrap();
        assert!(!ledger.table_exists(&db).await.unwrap());
        for version in ["foo", "bar"] {
            let tx = db.begin().await.unwrap();
            ledger.create_table(&tx).await.unwrap();
            assert!(ledger.table_exists(&tx).await.unwrap());
            assert_eq!(ledger.create_version(&tx, version).await.unwrap(), version);
            assert!(ledger.version_exists(&tx, version).await.unwrap());
            assert_eq!(ledger.versions(&tx).await.unwrap(), vec![version.to_owned()]);
            tx.rollback().await.unwrap();
            assert!(!ledger.table_exists(&db).await.unwrap(), "{:?}", db.dialect());
        }
        ledger.create_table(&db).await.unwrap();
        ledger.create_version(&db, "20240101000000").await.unwrap();
        assert!(ledger.delete_version(&db, "20240101000000").await.unwrap());
        assert!(!ledger.delete_version(&db, "20240101000000").await.unwrap());
        ledger.drop_table(&db).await.unwrap();
    }
}

#[tokio::test]
async fn sqlite_remove_column_keeps_the_index_on_the_columns_left() {
    for db in common::dbs("xa_remove").await {
        Migrator::new(
            &db,
            Migrations::new()
                .add(
                    1,
                    "hats",
                    F(|s: &mut Schema| {
                        s.create_table("xa_hats", |t| {
                            t.integer("hat_size").null();
                            t.string("hat_style").null();
                            t.string("hat_name").null();
                        });
                        s.add_index("xa_hats", ["hat_style", "hat_size"]).unique();
                        s.add_index("xa_hats", ["hat_size"]);
                    }),
                )
                .add(
                    2,
                    "drop_size",
                    F(|s: &mut Schema| {
                        s.remove_column("xa_hats", "hat_size");
                    }),
                ),
        )
        .timestamped_migrations(false)
        .up()
        .await
        .unwrap();
        let indexes = db.schema().indexes("xa_hats").await.unwrap();
        let names: Vec<&str> = indexes.iter().map(|i| i.name.as_str()).collect();
        match db.dialect() {
            // Rails: PostgreSQL drops every index that has the column.
            Dialect::Postgres => assert!(names.is_empty(), "{names:?}"),
            // Rails: SQLite's table copy keeps the multi-column index on what is left (still
            // unique) under its old name; the single-column one has nothing left and goes.
            Dialect::Sqlite => {
                assert_eq!(names, ["index_xa_hats_on_hat_style_and_hat_size"]);
                assert_eq!(indexes[0].columns, ["hat_style"]);
                assert!(indexes[0].unique);
            }
        }
    }
}
