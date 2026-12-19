//! Rails' extension rows (D913): `extension_migration_test.rb` and the extension tests of
//! `postgresql_adapter_test.rb`. PostgreSQL only: skipped when `ORM_PG_URL` is not set.
//! Extensions are database-wide, so the tests run one at a time.

// Tests fail by panicking.
#![allow(non_snake_case)]
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::reflect::Reflect;
use loco_orm::{raw, Db};

static LOCK: scratch::Serial = scratch::Serial::new("pg_extensions_cm_LOCK");

async fn up(db: &Db, f: fn(&mut Schema)) -> loco_orm::Result<()> {
    Migrator::new(db, Migrations::new().add(1, "ext", F(f)))
        .timestamped_migrations(false)
        .up()
        .await
        .map(|_| ())
}

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn enabled(db: &Db, name: &str) -> bool {
    db.schema().extension_enabled(name).await.unwrap()
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_enable_extension_migration_ignores_prefix_and_suffix(
) {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_enable").await else {
        return;
    };
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    up(&db, |s| s.enable_extension("hstore")).await.unwrap();
    assert!(
        enabled(&db, "hstore").await,
        "extension hstore should be enabled"
    );
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_enable_extension_migration_with_schema() {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_enable_schema").await else {
        return;
    };
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    run(&db, "DROP SCHEMA IF EXISTS other_schema CASCADE").await;
    run(&db, "CREATE SCHEMA other_schema").await;
    up(&db, |s| s.enable_extension("other_schema.hstore"))
        .await
        .unwrap();
    assert!(
        enabled(&db, "hstore").await,
        "extension hstore should be enabled"
    );
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    run(&db, "DROP SCHEMA IF EXISTS other_schema CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_disable_extension_migration_ignores_prefix_and_suffix(
) {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_disable").await else {
        return;
    };
    run(&db, "CREATE EXTENSION IF NOT EXISTS hstore").await;
    up(&db, |s| s.disable_extension("hstore")).await.unwrap();
    assert!(
        !enabled(&db, "hstore").await,
        "extension hstore should not be enabled"
    );
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_disable_extension_raises_when_dependent_objects_exist(
) {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_dependent").await else {
        return;
    };
    run(&db, "CREATE EXTENSION IF NOT EXISTS hstore").await;
    run(&db, "CREATE TABLE hstores (settings hstore)").await;
    let err = up(&db, |s| s.disable_extension("hstore"))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.to_lowercase()
            .contains("cannot drop extension hstore because other objects depend on it"),
        "{err}"
    );
    run(&db, "DROP TABLE IF EXISTS hstores").await;
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_disable_extension_drops_extension_when_cascading(
) {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_cascade").await else {
        return;
    };
    run(&db, "CREATE EXTENSION IF NOT EXISTS hstore").await;
    run(&db, "CREATE TABLE hstores (settings hstore)").await;
    up(&db, |s| s.disable_extension_cascade("hstore"))
        .await
        .unwrap();
    assert!(
        !enabled(&db, "hstore").await,
        "extension hstore should not be enabled"
    );
    run(&db, "DROP TABLE IF EXISTS hstores").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_extensions_omits_current_schema_name() {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_omits").await else {
        return;
    };
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    run(&db, "DROP SCHEMA IF EXISTS customschema CASCADE").await;
    run(&db, "CREATE SCHEMA customschema").await;
    run(&db, "CREATE EXTENSION hstore SCHEMA customschema").await;
    let all = db.schema().extensions().await.unwrap();
    assert!(all.contains(&"customschema.hstore".to_owned()), "{all:?}");
    run(&db, "DROP SCHEMA IF EXISTS customschema CASCADE").await;
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_extensions_includes_non_current_schema_name(
) {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_includes").await else {
        return;
    };
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    run(&db, "CREATE EXTENSION hstore").await;
    let all = db.schema().extensions().await.unwrap();
    assert!(all.contains(&"hstore".to_owned()), "{all:?}");
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_disable_extension_with_schema() {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_dis_schema").await else {
        return;
    };
    run(&db, "DROP SCHEMA IF EXISTS custom_schema CASCADE").await;
    run(&db, "CREATE SCHEMA custom_schema").await;
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    run(&db, "CREATE EXTENSION hstore SCHEMA custom_schema").await;
    up(&db, |s| s.disable_extension("custom_schema.hstore"))
        .await
        .unwrap();
    assert!(!enabled(&db, "hstore").await);
    run(&db, "DROP SCHEMA IF EXISTS custom_schema CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_disable_extension_without_schema() {
    let _g = LOCK.lock().await;
    let Some(db) = common::pg("cm_ext_dis_plain").await else {
        return;
    };
    run(&db, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    run(&db, "CREATE EXTENSION hstore").await;
    assert!(enabled(&db, "hstore").await);
    up(&db, |s| s.disable_extension("hstore")).await.unwrap();
    assert!(!enabled(&db, "hstore").await);
}
