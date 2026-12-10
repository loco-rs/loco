//! Unit XA (D1832): `SchemaMigration`, a ledger of text versions that a caller creates and
//! writes on any executor (a transaction included). Behaviour on SQLite always
//! and PostgreSQL when `ORM_PG_URL` is set; `docs/guide/querying.md` §514 is `guide_xa_page`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::migrate::SchemaMigration;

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
            assert_eq!(
                ledger.versions(&tx).await.unwrap(),
                vec![version.to_owned()]
            );
            tx.rollback().await.unwrap();
            assert!(
                !ledger.table_exists(&db).await.unwrap(),
                "{:?}",
                db.dialect()
            );
        }
        ledger.create_table(&db).await.unwrap();
        ledger.create_version(&db, "20240101000000").await.unwrap();
        assert!(ledger.delete_version(&db, "20240101000000").await.unwrap());
        assert!(!ledger.delete_version(&db, "20240101000000").await.unwrap());
        ledger.drop_table(&db).await.unwrap();
    }
}
