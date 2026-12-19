//! Rails `adapters/postgresql/datatype_test.rb` oid rows (D915): an `oid` column reads back and
//! takes a value past `i32::MAX` (it is unsigned 32-bit). PostgreSQL only: skipped when
//! `ORM_PG_URL` is not set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::Oid;
use loco_orm::prelude::*;

#[model(table_name = "postgresql_oids")]
pub struct PostgresqlOid {
    pub id: Id<PostgresqlOid>,
    pub obj_id: Oid,
}

async fn setup(schema: &str) -> Option<(Db, PostgresqlOid)> {
    let db = common::pg(schema).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "oids",
            F(|s: &mut Schema| {
                s.create_table("postgresql_oids", |t| {
                    t.id();
                    t.oid("obj_id");
                });
            }),
        ),
    )
    .timestamped_migrations(false)
    .up()
    .await
    .unwrap();
    let first = PostgresqlOid::new()
        .set(PostgresqlOid::obj_id, Oid(1234))
        .create()
        .on(&db)
        .await
        .unwrap();
    Some((db, first))
}

#[tokio::test]
async fn test_oid_values() {
    let Some((db, first)) = setup("cm_oid_values").await else {
        return;
    };
    let found = PostgresqlOid::find(first.id).on(&db).await.unwrap();
    assert_eq!(found.obj_id, Oid(1234));
}

#[tokio::test]
async fn test_update_oid() {
    let Some((db, first)) = setup("cm_oid_update").await else {
        return;
    };
    let new_value = Oid(2_147_483_648);
    first
        .clone()
        .change()
        .set(PostgresqlOid::obj_id, new_value)
        .update()
        .on(&db)
        .await
        .unwrap();
    let found = PostgresqlOid::find(first.id).on(&db).await.unwrap();
    assert_eq!(found.obj_id, new_value);
}
