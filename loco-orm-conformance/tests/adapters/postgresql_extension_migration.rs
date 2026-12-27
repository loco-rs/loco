//! `adapters/postgresql/extension_migration_test.rb` (`pg-extensions`): `enable_extension` and
//! `disable_extension` in a migration run under `table_name_prefix = "p_"` and
//! `table_name_suffix = "_s"`, which they ignore. `hstore` is installed once for the whole
//! shared database, so each test drops it first and puts it back in `public` afterwards.
use loco_orm::migrate::{Change, Migrations, Migrator, Schema, TableNames};
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

struct EnableHstore;
impl Change for EnableHstore {
    fn change(&self, s: &mut Schema) {
        s.enable_extension("hstore");
    }
}

struct DisableHstore;
impl Change for DisableHstore {
    fn change(&self, s: &mut Schema) {
        s.disable_extension("hstore");
    }
}

struct EnableHstoreInSchema;
impl Change for EnableHstoreInSchema {
    fn change(&self, s: &mut Schema) {
        s.enable_extension("other_schema.hstore");
    }
}

/// `ActiveRecord::Migrator.new(:up, [migration], ..).migrate`, with the prefix and suffix set.
async fn migrate_up(m: &Mig, migration: impl Change) {
    let names = TableNames::new("p_", "_s");
    Migrator::new(
        m.db(),
        Migrations::new()
            .add(1, "extension", migration)
            .table_names(&names),
    )
    .up()
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
}

async fn sql(m: &Mig, text: &str) {
    m.execute(text)
        .await
        .unwrap_or_else(|e| panic!("{text}: {e}"));
}

/// `@connection.extension_enabled?("hstore")`.
async fn enabled(m: &Mig) -> bool {
    m.db()
        .schema()
        .extension_enabled("hstore")
        .await
        .unwrap_or_else(|e| panic!("extension_enabled: {e}"))
}

/// The ensure blocks and the shared database's `hstore` back where the other tests expect it.
async fn restore(m: &Mig) {
    sql(m, "DROP SCHEMA IF EXISTS other_schema CASCADE").await;
    sql(m, "DROP TABLE IF EXISTS hstores").await;
    sql(m, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
    sql(m, "CREATE EXTENSION IF NOT EXISTS hstore SCHEMA public").await;
}

/// `@connection.disable_extension("hstore")` before the test body.
async fn start(m: &Mig) {
    sql(m, "DROP SCHEMA IF EXISTS other_schema CASCADE").await;
    sql(m, "DROP EXTENSION IF EXISTS hstore CASCADE").await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_enable_extension_migration_ignores_prefix_and_suffix(
) {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    start(&m).await;
    migrate_up(&m, EnableHstore).await;
    check("L57", &enabled(&m).await);
    restore(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_enable_extension_migration_with_schema() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    start(&m).await;
    sql(&m, "CREATE SCHEMA other_schema").await;
    migrate_up(&m, EnableHstoreInSchema).await;
    check("L67", &enabled(&m).await);
    restore(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_disable_extension_migration_ignores_prefix_and_suffix(
) {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    start(&m).await;
    sql(&m, "CREATE EXTENSION hstore").await;
    migrate_up(&m, DisableHstore).await;
    check("L78", &enabled(&m).await);
    restore(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_disable_extension_raises_when_dependent_objects_exist(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    start(&m).await;
    sql(&m, "CREATE EXTENSION hstore").await;
    m.apply(|s| {
        s.create_table("hstores", |t| {
            t.id();
            t.hstore("settings").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let r = m.apply(|s| s.disable_extension("hstore")).await;
    check_err("L87", &r);
    let message = r.err().map(|e| e.to_string()).unwrap_or_default();
    check_match(
        "L90",
        &message,
        r"(?i)cannot drop extension hstore because other objects depend on it",
    );
    restore(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__extension_migration__test_disable_extension_drops_extension_when_cascading(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    start(&m).await;
    sql(&m, "CREATE EXTENSION hstore").await;
    m.apply(|s| {
        s.create_table("hstores", |t| {
            t.id();
            t.hstore("settings").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| s.disable_extension_cascade("hstore"))
        .await
        .unwrap_or_else(|e| panic!("disable_extension: {e}"));
    check("L102", &enabled(&m).await);
    restore(&m).await;
}
