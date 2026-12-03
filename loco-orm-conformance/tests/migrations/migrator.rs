//! `migrator_test.rb`.
//!
//! Rails' `sensors(n)` are `n` migrations (versions 1..=n) that log `[direction,
//! version]` when they run. loco-orm's runner reports every migration it ran as an
//! `Applied { version, direction, .. }`, so the log is that list (`mig::calls`).
//! `Migrator.new(:up, migrations, …, target)` is `up_to(target)`; `:down` to a
//! target is `down_to(target)`; `current_version` is the highest applied version
//! in `status` (`mig::current_version`). Each test runs on a scratch database.
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm_conformance::mig::{self, Mig, Step};
use loco_orm_conformance::prelude::*;

/// `sensors(count)`: migrations that do nothing but run.
fn sensors(count: i64) -> Migrations {
    (1..=count).fold(Migrations::new(), |m, v| {
        m.add(v, &format!("sensor_{v}"), Step::new(|_| {}))
    })
}

#[tokio::test]
async fn migrator__test_migrator_one_up() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    let calls = migrator.up_to(1).await.map(|a| mig::calls(&a));
    check("L301", &calls);
    let calls = migrator.up_to(2).await.map(|a| mig::calls(&a));
    check("L305", &calls);
}

#[tokio::test]
async fn migrator__test_migrator_one_down() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    let calls = migrator.up().await.map(|a| mig::calls(&a));
    check("L312", &calls);
    let calls = migrator.down_to(1).await.map(|a| mig::calls(&a));
    check("L317", &calls);
}

#[tokio::test]
async fn migrator__test_migrator_rollback() {
    let m = Mig::new().await;
    // `migrator_class(3)`: a `MigrationContext` over three sensors; `rollback` is
    // one step down.
    let migrator = Migrator::new(m.db(), sensors(3));
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate: {e}"));
    check("L455", &mig::current_version(&migrator).await);
    for key in ["L458", "L461", "L464", "L467"] {
        // The last `rollback` has nothing left to undo; Rails does not raise.
        migrator
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
        check(key, &mig::current_version(&migrator).await);
    }
}
