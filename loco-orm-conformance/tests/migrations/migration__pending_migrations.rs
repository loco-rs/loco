//! `migration/pending_migrations_test.rb`.
//!
//! Rails runs these on a file-backed SQLite database only. `assert_no_pending_migrations`
//! is `Migration.check_all_pending!` (and the `CheckPending` middleware) not raising;
//! loco-orm has no such check, so it is read as "`status` lists no pending migration".
//! It records `nil` twice (`2.times`), so the port records `None` exactly when nothing
//! is pending. The `assert_pending_migrations` half (`PendingMigrationError`) has no
//! counterpart: see GAPS-PP.md.
use loco_orm::migrate::{Migrations, Migrator, State};
use loco_orm_conformance::mig::{Mig, Step};
use loco_orm_conformance::prelude::*;

/// The versions `status` lists as pending: `None` when there are none.
async fn pending(m: &Mig, migrations: &Migrations) -> Option<Vec<i64>> {
    let all = Migrator::new(m.db(), migrations.clone())
        .status()
        .await
        .unwrap_or_else(|e| panic!("status: {e}"));
    let versions: Vec<i64> = all
        .iter()
        .filter(|s| s.state == State::Pending)
        .map(|s| s.version)
        .collect();
    (!versions.is_empty()).then_some(versions)
}

/// `assert_no_pending_migrations`: `check_all_pending!` and the middleware, twice.
async fn assert_no_pending_migrations(m: &Mig, migrations: &Migrations) {
    for key in ["L112#0", "L112#1"] {
        check(key, &pending(m, migrations).await);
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
    // `create_migration "01", "create_foo"` is not needed: `run_migrations` with no
    // files migrates nothing, so the check is the same as the empty case after a run.
    let migrations = Migrations::new().add(1, "create_foo", Step::new(|_| {}));
    Migrator::new(m.db(), migrations.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    assert_no_pending_migrations(&m, &migrations).await;
}
