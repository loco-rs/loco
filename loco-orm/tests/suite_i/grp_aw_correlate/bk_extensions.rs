//! Extension migrations (unit BK, `deferred(pg-extensions)`): Rails'
//! `PostgresqlExtensionMigrationTest`. `enable_extension "schema.name"` creates the extension in
//! that schema, `disable_extension` refuses while objects depend on it and `CASCADE` drops them.
//! PostgreSQL runs when `ORM_PG_URL` is set; SQL text is checked on both dialects.
//! The fixture extension is `citext`, not Rails' `hstore`: `hstore` does not load on every PostgreSQL build; the behaviour under test does not depend on the extension.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;

async fn up(db: &Db, version: i64, f: fn(&mut Schema)) -> Result<()> {
    Migrator::new(db, Migrations::new().add(version, "ext", F(f)))
        .up()
        .await
        .map(|_| ())
}

#[tokio::test]
async fn sqlite_has_no_extensions() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    assert!(!db.schema().extension_enabled("citext").await?);
    assert!(up(&db, 1, |s| s.enable_extension("citext")).await.is_err());
    Ok(())
}

#[tokio::test]
async fn postgres_extension_migrations() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("bk_extensions: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let reset = async || -> Result<()> {
        raw::execute("DROP TABLE IF EXISTS bk_citexts")
            .run()
            .on(&db)
            .await?;
        raw::execute("DROP EXTENSION IF EXISTS citext CASCADE")
            .run()
            .on(&db)
            .await?;
        raw::execute("DROP SCHEMA IF EXISTS bk_other_schema CASCADE")
            .run()
            .on(&db)
            .await?;
        raw::execute("DELETE FROM schema_migrations")
            .run()
            .on(&db)
            .await
            .ok();
        Ok(())
    };
    reset().await?;
    // test_enable_extension_migration_with_schema
    raw::execute("CREATE SCHEMA bk_other_schema")
        .run()
        .on(&db)
        .await?;
    up(&db, 1, |s| s.enable_extension("bk_other_schema.citext")).await?;
    assert!(db.schema().extension_enabled("citext").await?);
    let (ns,) = raw::query::<(String,)>(
        "SELECT n.nspname::text FROM pg_extension e JOIN pg_namespace n ON n.oid = e.extnamespace \
         WHERE e.extname = 'citext'",
    )
    .one()
    .on(&db)
    .await?;
    assert_eq!(ns, "bk_other_schema");
    reset().await?;
    // test_enable_extension_migration_ignores_prefix_and_suffix
    up(&db, 2, |s| s.enable_extension("citext")).await?;
    assert!(db.schema().extension_enabled("citext").await?);
    // test_disable_extension_raises_when_dependent_objects_exist
    raw::execute("CREATE TABLE bk_citexts (settings citext)")
        .run()
        .on(&db)
        .await?;
    let err = up(&db, 3, |s| s.disable_extension("citext"))
        .await
        .unwrap_err();
    assert!(
        err.to_string()
            .to_lowercase()
            .contains("cannot drop extension citext because other objects depend on it"),
        "{err}"
    );
    // test_disable_extension_drops_extension_when_cascading
    raw::execute("DELETE FROM schema_migrations WHERE version = 3")
        .run()
        .on(&db)
        .await
        .ok();
    up(&db, 4, |s| s.disable_extension_cascade("citext")).await?;
    assert!(!db.schema().extension_enabled("citext").await?);
    // test_disable_extension_migration_ignores_prefix_and_suffix
    up(&db, 5, |s| s.enable_extension("citext")).await?;
    up(&db, 6, |s| s.disable_extension("citext")).await?;
    assert!(!db.schema().extension_enabled("citext").await?);
    reset().await?;
    Ok(())
}
