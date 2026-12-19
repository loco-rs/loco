//! Extension DDL and reflection (SA, D953): Rails `enable_extension` / `disable_extension` with
//! and without a schema, `force: :cascade`, `extensions` and `extension_enabled?`
//! (`adapters/postgresql/extension_migration_test.rb`, `postgresql_adapter_test.rb`).
//! PostgreSQL runs when `ORM_PG_URL` is set; SQLite answers `Error::Unsupported` and no extensions.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn run(db: &Db, version: i64, f: fn(&mut Schema)) -> Result<()> {
    Migrator::new(db, Migrations::new().add(version, "step", Step(f)))
        .up()
        .await
        .map(|_| ())
}

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let err = run(&db, 1, |s| s.enable_extension("hstore"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    assert!(db.schema().extensions().await.unwrap().is_empty());
    assert!(!db.schema().extension_enabled("hstore").await.unwrap());
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("pg_extensions: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    let schema = db.schema();
    for sql in [
        "DROP TABLE IF EXISTS pgx_hstores",
        "DROP SCHEMA IF EXISTS other_schema CASCADE",
        "DROP SCHEMA IF EXISTS customschema CASCADE",
        "DROP EXTENSION IF EXISTS hstore CASCADE",
        "DELETE FROM schema_migrations",
    ] {
        // The migration table may not exist on a fresh database.
        let _ = raw::execute(sql).run().on(&db).await;
    }

    // enable_extension, and disable_extension, through a migration.
    run(&db, 1, |s| s.enable_extension("hstore")).await.unwrap();
    assert!(schema.extension_enabled("hstore").await.unwrap());
    assert!(schema
        .extensions()
        .await
        .unwrap()
        .contains(&"hstore".to_owned()));
    run(&db, 2, |s| s.disable_extension("hstore"))
        .await
        .unwrap();
    assert!(!schema.extension_enabled("hstore").await.unwrap());
    // Disabling one that is not there is not an error.
    run(&db, 3, |s| s.disable_extension("hstore"))
        .await
        .unwrap();

    // enable_extension with a schema installs it there; reflection names the schema.
    exec(&db, "CREATE SCHEMA other_schema").await;
    run(&db, 4, |s| s.enable_extension("other_schema.hstore"))
        .await
        .unwrap();
    assert!(schema.extension_enabled("hstore").await.unwrap());
    assert!(schema
        .extension_enabled("other_schema.hstore")
        .await
        .unwrap());
    assert!(schema
        .extensions()
        .await
        .unwrap()
        .contains(&"other_schema.hstore".to_owned()));
    // disable_extension with a schema drops it by its name.
    run(&db, 5, |s| s.disable_extension("other_schema.hstore"))
        .await
        .unwrap();
    assert!(!schema
        .extension_enabled("other_schema.hstore")
        .await
        .unwrap());
    exec(&db, "DROP SCHEMA other_schema CASCADE").await;

    // Extensions created outside the DSL read the same way: one in a custom schema carries it,
    // one in the current schema does not.
    exec(&db, "CREATE SCHEMA customschema").await;
    exec(&db, "CREATE EXTENSION hstore SCHEMA customschema").await;
    assert!(schema
        .extensions()
        .await
        .unwrap()
        .contains(&"customschema.hstore".to_owned()));
    exec(&db, "DROP SCHEMA customschema CASCADE").await;
    exec(&db, "CREATE EXTENSION hstore").await;
    let listed = schema.extensions().await.unwrap();
    assert!(listed.contains(&"hstore".to_owned()), "{listed:?}");
    assert!(!listed.iter().any(|e| e == "plpgsql"));
    exec(&db, "DROP EXTENSION hstore").await;

    // A table column depends on the extension: disabling it fails, and cascading drops both.
    run(&db, 6, |s| s.enable_extension("hstore")).await.unwrap();
    exec(&db, "CREATE TABLE pgx_hstores (settings hstore)").await;
    let err = run(&db, 7, |s| s.disable_extension("hstore"))
        .await
        .unwrap_err();
    assert!(
        err.to_string()
            .to_lowercase()
            .contains("cannot drop extension hstore because other objects depend on it"),
        "{err}"
    );
    assert!(schema.extension_enabled("hstore").await.unwrap());
    run(&db, 8, |s| s.disable_extension_cascade("hstore"))
        .await
        .unwrap();
    assert!(!schema.extension_enabled("hstore").await.unwrap());
    exec(&db, "DROP TABLE IF EXISTS pgx_hstores").await;
}
