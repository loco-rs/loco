//! `migration/pending_migrations_test.rb`.
//!
//! Rails runs these on a file-backed SQLite database only. `check_all_pending!` and
//! the `CheckPending` middleware are `Migrator::check_pending`: `Ok` when nothing is
//! pending, `Error::PendingMigrations` (Rails `PendingMigrationError`) otherwise.
//! Rails' message is "Migrations are pending." with its `bin/rails db:migrate` advice and the
//! paths of the files; loco-orm's says "migrations are pending" and lists the versions.
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm_conformance::mig::{Mig, Step};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// A migration file with an empty class body.
fn empty() -> Step {
    Step::new(|_| {})
}

/// `assert_no_pending_migrations`: `check_all_pending!`, which records `nil` when nothing
/// raised, and the middleware, which must let the request through (`app.verify`), twice.
async fn assert_no_pending_migrations(m: &Mig, migrations: &Migrations) {
    let migrator = Migrator::new(m.db(), migrations.clone());
    for key in ["L112#0", "L112#1"] {
        let raised = migrator.check_pending().await.err().map(|e| e.to_string());
        check(key, &raised);
        migrator
            .check_pending()
            .await
            .unwrap_or_else(|e| panic!("the request did not go through: {e}"));
    }
}

/// `assert_includes error.message, ..`: that migrations are pending (L100), and each of them
/// (L102), here by version.
fn check_message(error: &loco_orm::Result<()>, versions: &[i64]) {
    let message = error
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match("L100", &message, "^migrations are pending");
    for version in versions {
        check_match("L102", &message, &format!(r"\b{version}\b"));
    }
}

/// `assert_pending_migrations`: `check_all_pending!` (L92) and the middleware
/// (L96) raise `PendingMigrationError`, twice; the only pending migration is version 1.
async fn assert_pending_migrations(m: &Mig, migrations: &Migrations) {
    let migrator = Migrator::new(m.db(), migrations.clone());
    for _ in 0..2 {
        check_err("L92", &migrator.check_pending().await);
        let error = migrator.check_pending().await;
        check_err("L96", &error);
        check_message(&error, &[1]);
    }
}

#[tokio::test]
async fn migration__pending_migrations__test_okay_with_no_migrations() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    assert_no_pending_migrations(&m, &Migrations::new()).await;
}

#[tokio::test]
async fn migration__pending_migrations__test_checks_if_supported() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    // `run_migrations` with no files.
    let migrations = Migrations::new();
    Migrator::new(m.db(), migrations.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    assert_no_pending_migrations(&m, &migrations).await;
}

#[tokio::test]
async fn migration__pending_migrations__test_errors_if_pending() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let migrations = Migrations::new().add(1, "create_foo", empty());
    assert_pending_migrations(&m, &migrations).await;
}

#[tokio::test]
async fn migration__pending_migrations__test_understands_migrations_created_out_of_order() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let migrations = Migrations::new().add(5, "create_bar", empty());
    Migrator::new(m.db(), migrations.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("run_migrations: {e}"));
    assert_no_pending_migrations(&m, &migrations).await;
    // A migration created at 01, older than the applied 05.
    let migrations = migrations.add(1, "create_foo", empty());
    assert_pending_migrations(&m, &migrations).await;
}

/// `check_all_pending!` raises one error for all the configured databases; `check_pending`
/// asks one, so the first with a pending migration is the error.
async fn check_all_pending(databases: &[(&Mig, &Migrations)]) -> loco_orm::Result<()> {
    for (m, migrations) in databases {
        Migrator::new(m.db(), (*migrations).clone())
            .check_pending()
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn migration__pending_migrations__test_with_multiple_database() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "check-all-pending") {
        return;
    }
    let primary = Mig::new().await;
    let secondary = primary.secondary().await;
    let bar = Migrations::new().add(1, "create_bar", empty());
    let foo = Migrations::new().add(2, "create_foo", empty());
    let all = [(&primary, &bar), (&secondary, &foo)];
    // `assert_pending_migrations("01_create_bar.rb", "02_create_foo.rb")`: neither database
    // has run its migration.
    for _ in 0..2 {
        check_err("L92", &check_all_pending(&all).await);
        let error = check_all_pending(&all).await;
        check_err("L96", &error);
        check_message(&error, &[1, 2]);
    }
    // `establish_connection(:secondary); run_migrations`: the primary is still pending.
    Migrator::new(secondary.db(), foo.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("secondary: {e}"));
    // `establish_connection(:primary); run_migrations`.
    Migrator::new(primary.db(), bar.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("primary: {e}"));
    for key in ["L112#0", "L112#1"] {
        let raised = check_all_pending(&all).await.err().map(|e| e.to_string());
        check(key, &raised);
        check_all_pending(&all)
            .await
            .unwrap_or_else(|e| panic!("the request did not go through: {e}"));
    }
}

// ---- unit DT (D235): a logger on the database ----------------------------------------------------

/// `ActiveRecord::Base.logger = ::Logger.new(StringIO.new)`: a statement hook that writes each
/// statement to a buffer, the typed logger (SPEC §7.8).
fn log_to_buffer(db: &loco_orm::Db) -> std::sync::Arc<std::sync::Mutex<String>> {
    let buffer: std::sync::Arc<std::sync::Mutex<String>> = std::sync::Arc::default();
    let sink = std::sync::Arc::clone(&buffer);
    db.on_statement(move |event| {
        if let Ok(mut out) = sink.lock() {
            out.push_str(event.sql());
            out.push('\n');
        }
    });
    buffer
}

#[tokio::test]
async fn migration__pending_migrations__test_with_stdlib_logger() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    log_to_buffer(m.db());
    let migrator = Migrator::new(m.db(), Migrations::new());
    // `assert_nothing_raised { CheckPending.new(proc { }).call({}) }`
    let raised = migrator.check_pending().await.err().map(|e| e.to_string());
    check("L84", &raised);
}
