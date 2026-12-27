//! Postgres `referential_integrity_test.rb` rows, against `ORM_PG_URL`.
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::unwrap_in_result
)]

use super::scratch;
use loco_orm::integrity::{check_all_foreign_keys_valid, disable_referential_integrity};
use loco_orm::{raw, Db, Error};

static SERIAL: scratch::Serial = scratch::Serial::new("qr_pg_integrity_SERIAL");

/// A database of this file's own: the check reads every schema, and a table another test
/// drops meanwhile would fail it.
async fn pg() -> Option<Db> {
    Some(crate::common::pg_database("integrity").await?.0)
}

async fn one(db: &impl loco_orm::exec::Primary) -> i64 {
    raw::query::<(i64,)>("SELECT 1::bigint")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_does_not_break_transactions() {
    let _g = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    db.transaction::<_, _, Error>(async |tx| {
        disable_referential_integrity::<_, _, Error, _>(tx, async || {
            assert_eq!(one(tx).await, 1);
            Ok(())
        })
        .await?;
        assert_eq!(one(tx).await, 1);
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_does_not_break_nested_transactions() {
    let _g = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |inner| {
            disable_referential_integrity::<_, _, Error, _>(inner, async || {
                assert_eq!(one(inner).await, 1);
                Ok(())
            })
            .await
        })
        .await?;
        assert_eq!(one(tx).await, 1);
        Ok(())
    })
    .await
    .unwrap();
}

#[derive(Debug)]
enum Mistake {
    Db(Error),
    Programmer,
}
impl From<Error> for Mistake {
    fn from(e: Error) -> Self {
        Self::Db(e)
    }
}
impl loco_orm::AsDbError for Mistake {
    fn as_db_error(&self) -> Option<&Error> {
        match self {
            Self::Db(e) => Some(e),
            Self::Programmer => None,
        }
    }
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_only_catch_active_record_errors_others_bubble_up(
) {
    let _g = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    let r =
        disable_referential_integrity::<_, (), Mistake, _>(&db, async || Err(Mistake::Programmer))
            .await;
    assert!(matches!(r, Err(Mistake::Programmer)), "{r:?}");
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_all_foreign_keys_valid_having_foreign_keys_in_multiple_schemas(
) {
    let _g = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    raw::execute("DROP SCHEMA IF EXISTS referential_integrity_test_schema CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE SCHEMA referential_integrity_test_schema")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE referential_integrity_test_schema.nodes (
            id BIGSERIAL, parent_id INT NOT NULL, PRIMARY KEY(id),
            CONSTRAINT fk_parent_node FOREIGN KEY(parent_id)
              REFERENCES referential_integrity_test_schema.nodes(id))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let count = raw::query::<(i64,)>(
        "SELECT count(*) FROM information_schema.table_constraints
         WHERE constraint_schema = 'referential_integrity_test_schema'
           AND constraint_type = 'FOREIGN KEY'",
    )
    .one()
    .on(&db)
    .await
    .unwrap()
    .0;
    assert_eq!(count, 1);
    let checked = check_all_foreign_keys_valid(&db).await;
    raw::execute("DROP SCHEMA referential_integrity_test_schema CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    checked.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__referential_integrity__test_all_foreign_keys_valid_having_foreign_keys_with_partitioned_table(
) {
    let _g = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    for t in [
        "DROP TABLE IF EXISTS partitioned_table_with_foreign_key CASCADE",
        "DROP TABLE IF EXISTS table_referenced_by_partioned_table CASCADE",
        "CREATE TABLE table_referenced_by_partioned_table (id BIGSERIAL, PRIMARY KEY(id))",
        "CREATE TABLE partitioned_table_with_foreign_key (
            id BIGSERIAL, company_id INT NOT NULL, PRIMARY KEY(company_id, id),
            CONSTRAINT fk_reference FOREIGN KEY(company_id)
              REFERENCES table_referenced_by_partioned_table(id)
         ) PARTITION BY LIST (company_id)",
        "CREATE TABLE partitioned_table_with_foreign_key_1 PARTITION OF partitioned_table_with_foreign_key FOR VALUES IN (1)",
    ] {
        raw::execute(t).run().on(&db).await.unwrap();
    }
    let checked = check_all_foreign_keys_valid(&db).await;
    let invalid = raw::query::<(i64,)>(
        "SELECT count(*) FROM pg_constraint WHERE convalidated = false
         AND conrelid::regclass IN ('partitioned_table_with_foreign_key'::regclass,
                                    'partitioned_table_with_foreign_key_1'::regclass)",
    )
    .one()
    .on(&db)
    .await
    .unwrap()
    .0;
    for t in [
        "DROP TABLE IF EXISTS partitioned_table_with_foreign_key CASCADE",
        "DROP TABLE IF EXISTS table_referenced_by_partioned_table CASCADE",
    ] {
        raw::execute(t).run().on(&db).await.unwrap();
    }
    checked.unwrap();
    assert_eq!(invalid, 0);
}
