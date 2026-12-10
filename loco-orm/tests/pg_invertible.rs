//! Rails `adapters/postgresql/invertible_migration_test.rb` rows (D914): an expression index,
//! and a check constraint / foreign key added unvalidated then validated, each migrated up and
//! back down. PostgreSQL only: skipped when `ORM_PG_URL` is not set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::reflect::Reflect;
use loco_orm::{raw, Db};

async fn migrate(db: &Db, f: fn(&mut Schema)) -> Migrator<'_> {
    let m = Migrator::new(db, Migrations::new().add(1, "inv", F(f))).timestamped_migrations(false);
    m.up().await.unwrap();
    m
}

#[tokio::test]
async fn test_migrate_revert_add_index_with_expression() {
    let Some(db) = common::pg("cm_inv_expr").await else {
        return;
    };
    let m = migrate(&db, |s| {
        s.create_table("settings", |t| {
            t.json("data");
        });
        s.add_index("settings", Vec::<&str>::new())
            .expression("(data->'foo')")
            .using("gin")
            .name("index_settings_data_foo");
    })
    .await;
    assert!(db.schema().table_exists("settings").await.unwrap());
    assert!(
        db.schema()
            .index_name_exists("settings", "index_settings_data_foo")
            .await
            .unwrap(),
        "index on index_settings_data_foo should exist"
    );
    m.down(1).await.unwrap();
    assert!(!db.schema().table_exists("settings").await.unwrap());
}

#[tokio::test]
async fn test_migrate_revert_add_and_validate_check_constraint() {
    let Some(db) = common::pg("cm_inv_check").await else {
        return;
    };
    raw::execute("CREATE TABLE settings (value integer)")
        .run(&db)
        .await
        .unwrap();
    let m = migrate(&db, |s| {
        s.add_check_not_valid("settings", "positive_value", "value >= 0");
        s.validate_check("settings", "positive_value");
    })
    .await;
    assert!(db
        .schema()
        .check_constraint_name_exists("settings", "ck_settings_positive_value")
        .await
        .unwrap());
    m.down(1).await.unwrap();
    assert!(!db
        .schema()
        .check_constraint_name_exists("settings", "ck_settings_positive_value")
        .await
        .unwrap());
}

#[tokio::test]
async fn test_migrate_revert_add_and_validate_foreign_key() {
    let Some(db) = common::pg("cm_inv_fk").await else {
        return;
    };
    raw::execute("CREATE TABLE foos (id bigserial PRIMARY KEY)")
        .run(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE bars (id bigserial PRIMARY KEY, foo_id integer)")
        .run(&db)
        .await
        .unwrap();
    let m = migrate(&db, |s| {
        s.add_foreign_key_to("bars", "foos").validate(false);
        s.validate_foreign_key_to("bars", "foos");
    })
    .await;
    assert!(db
        .schema()
        .foreign_key_exists("bars", "foos")
        .await
        .unwrap());
    m.down(1).await.unwrap();
    assert!(!db
        .schema()
        .foreign_key_exists("bars", "foos")
        .await
        .unwrap());
}
