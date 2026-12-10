//! The failure rows of Rails' `schema_test.rb` schema DDL (D1956): dropping a missing schema,
//! renaming a missing one, and renaming onto an existing name each fail on PostgreSQL, and the
//! failed migration leaves the other schema alone. The success rows are `m2_features.rs`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::reflect::Reflect;

#[tokio::test]
async fn schema_ddl_failures() {
    let Some(db) = common::pg("ea22_schema_ddl_errors").await else {
        return;
    };
    for n in ["ea22_a", "ea22_b", "ea22_missing"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {n} CASCADE"))
            .run(&db)
            .await
            .unwrap();
    }
    Migrator::new(
        &db,
        Migrations::new()
            .add(1, "a", F(|s| s.create_schema("ea22_a")))
            .add(2, "b", F(|s| s.create_schema("ea22_b"))),
    )
    .up()
    .await
    .unwrap();

    // test_drop_schema_with_nonexisting_schema
    let r = Migrator::new(
        &db,
        Migrations::new().add(10, "drop", F(|s| s.drop_schema("ea22_missing"))),
    )
    .up()
    .await;
    assert!(r.is_err());

    // test_rename_schema_with_nonexisting_schema
    let r = Migrator::new(
        &db,
        Migrations::new().add(
            11,
            "rename",
            F(|s| s.rename_schema("ea22_missing", "ea22_x")),
        ),
    )
    .up()
    .await;
    assert!(r.is_err());

    // test_rename_schema_with_existing_target_name
    let r = Migrator::new(
        &db,
        Migrations::new().add(12, "rename", F(|s| s.rename_schema("ea22_a", "ea22_b"))),
    )
    .up()
    .await;
    assert!(r.is_err());
    let names = db.schema().schema_names().await.unwrap();
    assert!(names.contains(&"ea22_a".to_owned()), "{names:?}");
    assert!(names.contains(&"ea22_b".to_owned()), "{names:?}");

    for n in ["ea22_a", "ea22_b"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {n} CASCADE"))
            .run(&db)
            .await
            .unwrap();
    }
}
