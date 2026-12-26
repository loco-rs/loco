//! `migrator_test.rb`.
//!
//! Rails' `sensors(n)` are `n` migrations (versions 1..=n) that log `[direction,
//! version]` when they run. loco-orm's runner reports every migration it ran as an
//! `Applied { version, direction, .. }`, so the log is that list (`mig::calls`).
//! `Migrator.new(:up, migrations, …, target)` is `up_to(target)`; `:down` to a
//! target is `down_to(target)`; `current_version` is the highest applied version
//! in `status` (`mig::current_version`). Each test runs on a scratch database.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use loco_orm::migrate::{
    class_name, Applied, Change, DatabaseTasks, Direction, MigrateOptions, MigrationState,
    Migrations, Migrator, Schema, Status,
};
use loco_orm_conformance::mig::{self, Mig, Step};
use loco_orm_conformance::oracle::{check_held, check_passes, Dialect};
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

// ---- Sensors, versions and status ----------------------------------------------------

/// `Sensor.new(name, version)` for each `(version, name)`: migrations that do nothing
/// but run.
fn named(list: &[(i64, &str)]) -> Migrations {
    list.iter().fold(Migrations::new(), |m, (v, name)| {
        m.add(*v, name, Step::new(|_| {}))
    })
}

/// `@schema_migration.create_version(v)`: record a version as applied without running
/// it. `up` creates `schema_migrations`, also with nothing to run.
async fn create_version(m: &Mig, version: i64) {
    Migrator::new(m.db(), Migrations::new())
        .up()
        .await
        .unwrap_or_else(|e| panic!("schema_migrations: {e}"));
    m.execute(&format!(
        "INSERT INTO schema_migrations (version, name, applied_at) \
         VALUES ({version}, 'v{version}', CURRENT_TIMESTAMP)"
    ))
    .await
    .unwrap_or_else(|e| panic!("create_version: {e}"));
}

/// `sensor.went_up` / `sensor.went_down`: the runner ran that version that way.
fn went(applied: &[Applied], version: i64, direction: Direction) -> bool {
    applied
        .iter()
        .any(|a| a.version == version && a.direction == direction)
}

/// `migrations_status`: `[up|down, "%.3d", name]` per migration, read from the line `db:migrate:status`
/// prints for it.
pub(crate) fn migrations_status(statuses: &[Status]) -> Vec<[String; 3]> {
    statuses
        .iter()
        .map(|s| {
            let line = s.to_string();
            let (state, rest) = line.trim_start().split_once(' ').unwrap_or_default();
            let (version, name) = rest.trim_start().split_once(' ').unwrap_or_default();
            [state, version, name.trim_start()].map(str::to_owned)
        })
        .collect()
}

/// `migrator.get_all_versions`: every version recorded in `schema_migrations`.
async fn all_versions(migrator: &Migrator<'_>) -> loco_orm::Result<Vec<i64>> {
    Ok(migrator
        .status()
        .await?
        .iter()
        .filter(|s| s.state != MigrationState::Pending)
        .map(|s| s.version)
        .collect())
}

/// The migrations of Rails' fixture directory `name`.
fn fixture(name: &str) -> Migrations {
    let tree = mig::FixtureTree::new(&[name]);
    Migrations::from_dir(tree.path(name)).unwrap_or_else(|e| panic!("from_dir: {e}"))
}

#[tokio::test]
async fn migrator__test_finds_pending_migrations() {
    let m = Mig::new().await;
    create_version(&m, 1).await;
    let migrator = Migrator::new(m.db(), named(&[(1, "foo"), (3, "bar")]));
    let pending: Option<Vec<Status>> = migrator.status().await.ok().map(|all| {
        all.into_iter()
            .filter(|s| s.state == MigrationState::Pending)
            .collect()
    });
    check("L146", &pending.as_ref().map(Vec::len));
    // `migration_list.last`, the `Migration` object itself.
    let last =
        pending.is_some_and(|p| p.first().is_some_and(|s| s.version == 3 && s.name == "bar"));
    check_passes("L147", last);
}

#[tokio::test]
async fn migrator__test_migrations_status() {
    let m = Mig::new().await;
    create_version(&m, 2).await;
    create_version(&m, 10).await;
    let status = Migrator::new(m.db(), fixture("valid")).status().await;
    check("L156", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn migrator__test_migrations_status_order_new_and_old_version() {
    let m = Mig::new().await;
    for v in [230, 231, 20_210_716_122_844, 20_210_716_123_013] {
        create_version(&m, v).await;
    }
    let status = Migrator::new(m.db(), fixture("old_and_new_versions"))
        .status()
        .await;
    check("L171", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn migrator__test_migrations_status_order_new_and_old_version_applied_out_of_order() {
    let m = Mig::new().await;
    // The newer migration is applied and the older one is not.
    for v in [230, 231, 20_210_716_123_013] {
        create_version(&m, v).await;
    }
    let status = Migrator::new(m.db(), fixture("old_and_new_versions"))
        .status()
        .await;
    check("L191", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn migrator__test_migrator_interleaved_migrations() {
    let m = Mig::new().await;
    let pass_one = Migrator::new(m.db(), named(&[(1, "One")]));
    let ran = pass_one.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L250", &went(&ran, 1, Direction::Up));
    check("L251", &went(&ran, 1, Direction::Down));

    let pass_two = Migrator::new(m.db(), named(&[(1, "One"), (3, "Three")]));
    let ran = pass_two.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L255", &went(&ran, 1, Direction::Up));
    check("L256", &went(&ran, 3, Direction::Up));
    // `pass_two.all? { |x| !x.went_down }`
    check("L257", &!ran.iter().any(|a| a.direction == Direction::Down));

    // `:down` without a target reverts what is applied: One and Three, not Two.
    let pass_three = Migrator::new(m.db(), named(&[(1, "One"), (2, "Two"), (3, "Three")]));
    let ran = pass_three
        .down_to(0)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L264", &went(&ran, 1, Direction::Down));
    check("L265", &went(&ran, 2, Direction::Down));
    check("L266", &went(&ran, 3, Direction::Down));
}

/// Rails' `Sensor`: `up` sets `went_up`, `down` sets `went_down`.
#[derive(Clone, Default)]
struct Sensor {
    went_up: Arc<AtomicBool>,
    went_down: Arc<AtomicBool>,
}

impl Sensor {
    /// `Sensor.new(nil, 0), Sensor.new(nil, 1), Sensor.new(nil, 2)`, and the migrations they are.
    fn three() -> (Vec<Self>, Migrations) {
        let sensors: Vec<Self> = (0..3).map(|_| Self::default()).collect();
        let migrations = sensors
            .iter()
            .zip(0_i64..)
            .fold(Migrations::new(), |m, (s, v)| {
                m.add(v, &format!("sensor_{v}"), s.clone())
            });
        (sensors, migrations)
    }

    fn went_up(&self) -> bool {
        self.went_up.load(Ordering::SeqCst)
    }

    fn went_down(&self) -> bool {
        self.went_down.load(Ordering::SeqCst)
    }
}

/// Set `flag` when the migration's data step runs.
fn sense(s: &mut Schema, flag: &Arc<AtomicBool>) {
    let flag = flag.clone();
    s.run(move |_| {
        flag.store(true, Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    });
}

impl Change for Sensor {
    fn up(&self, s: &mut Schema) {
        sense(s, &self.went_up);
    }

    fn down(&self, s: &mut Schema) {
        sense(s, &self.went_down);
    }
}

/// `test_up_calls_up`, which `test_down_calls_down` runs first.
async fn up_calls_up(m: &Mig) {
    let (sensors, migrations) = Sensor::three();
    let migrator = Migrator::new(m.db(), migrations);
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L273", &sensors.iter().all(Sensor::went_up));
    check("L274", &sensors.iter().all(|s| !s.went_down()));
    check("L275", &mig::current_version(&migrator).await);
}

#[tokio::test]
async fn migrator__test_up_calls_up() {
    let m = Mig::new().await;
    up_calls_up(&m).await;
}

#[tokio::test]
async fn migrator__test_down_calls_down() {
    let m = Mig::new().await;
    up_calls_up(&m).await;

    // `Migrator.new(:down, list)` with no target reverts every migration.
    let (sensors, migrations) = Sensor::three();
    let migrator = Migrator::new(m.db(), migrations);
    migrator
        .down(u32::MAX)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L284", &sensors.iter().all(|s| !s.went_up()));
    check("L285", &sensors.iter().all(Sensor::went_down));
    check("L286", &mig::current_version(&migrator).await);
}

#[tokio::test]
async fn migrator__test_current_version() {
    let m = Mig::new().await;
    create_version(&m, 1000).await;
    // `MigrationContext.new("db/migrate")`: no migration files, one recorded version.
    let migrator = Migrator::new(m.db(), Migrations::new());
    check("L294", &mig::current_version(&migrator).await);
}

#[tokio::test]
async fn migrator__test_migrator_one_up_one_down() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    let calls = migrator.up_to(1).await.map(|a| mig::calls(&a));
    check("L324", &calls);
    let calls = migrator.down_to(0).await.map(|a| mig::calls(&a));
    check("L328", &calls);
}

#[tokio::test]
async fn migrator__test_migrator_double_up() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    check("L334", &mig::current_version(&migrator).await);
    let calls = migrator.up_to(1).await.map(|a| mig::calls(&a));
    check("L337", &calls);
    let calls = migrator.up_to(1).await.map(|a| mig::calls(&a));
    check("L341", &calls);
}

#[tokio::test]
async fn migrator__test_migrator_double_down() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    check("L348", &mig::current_version(&migrator).await);
    // `run` is the one migration, up and then down; nothing the second time down.
    let calls = migrator.run(1, Direction::Up).await;
    let calls = calls.map(|a| mig::calls(a.as_slice()));
    check("L351", &calls);
    let calls = migrator.run(1, Direction::Down).await;
    let calls = calls.map(|a| mig::calls(a.as_slice()));
    check("L356", &calls);
    let calls = migrator.run(1, Direction::Down).await;
    let calls = calls.map(|a| mig::calls(a.as_slice()));
    check("L360", &calls);
    check("L362", &mig::current_version(&migrator).await);
}

#[tokio::test]
async fn migrator__test_target_version_zero_should_run_only_once() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    let calls = migrator.up_to(1).await.map(|a| mig::calls(&a));
    check("L393", &calls);
    let calls = migrator.down_to(0).await.map(|a| mig::calls(&a));
    check("L398", &calls);
    let calls = migrator.down_to(0).await.map(|a| mig::calls(&a));
    check("L403", &calls);
}

#[tokio::test]
async fn migrator__test_migrator_going_down_due_to_version_target() {
    let m = Mig::new().await;
    let migrations = sensors(3);
    let migrator = Migrator::new(m.db(), migrations.clone());
    let calls = migrator.up_to(1).await.map(|a| mig::calls(&a));
    check("L412", &calls);
    // `migrate(0)`: the target is below the current version, so it goes down.
    let tasks = DatabaseTasks::new("db");
    let to_zero = MigrateOptions {
        version: Some("0".to_owned()),
        ..MigrateOptions::default()
    };
    let down = tasks.migrate(m.db(), &migrations, &to_zero).await;
    check("L416", &down.map(|o| mig::calls(&o.applied)));
    let up = tasks
        .migrate(m.db(), &migrations, &MigrateOptions::default())
        .await;
    check("L420", &up.map(|o| mig::calls(&o.applied)));
}

#[tokio::test]
async fn migrator__test_migrator_db_has_no_schema_migrations_table() {
    let mut m = Mig::new().await;
    // `@schema_migration.drop_table`: the scratch database has none yet.
    check(
        "L476",
        &!m.catalog().table_exists("schema_migrations").await,
    );
    let migrator = Migrator::new(m.db(), sensors(3));
    migrator
        .up_to(1)
        .await
        .unwrap_or_else(|e| panic!("up_to: {e}"));
    check("L478", &m.catalog().table_exists("schema_migrations").await);
}

/// `migrator.forward(steps)`: the next `steps` migrations. `down` counts steps, `up_to` takes the
/// version to reach, and counting on from the current one fails where none are left.
pub(crate) async fn forward(migrator: &Migrator<'_>, steps: i64) {
    let current = mig::current_version(migrator)
        .await
        .unwrap_or_else(|e| panic!("current_version: {e}"));
    migrator
        .up_to(current + steps)
        .await
        .unwrap_or_else(|e| panic!("up_to: {e}"));
}

#[tokio::test]
async fn migrator__test_migrator_forward() {
    if known_gap(Dialect::Sqlite, "migrator-forward")
        || known_gap(Dialect::Postgres, "migrator-forward")
    {
        return;
    }
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    migrator
        .up_to(1)
        .await
        .unwrap_or_else(|e| panic!("up_to: {e}"));
    check("L486", &mig::current_version(&migrator).await);
    forward(&migrator, 2).await;
    check("L489", &mig::current_version(&migrator).await);
    // `forward`: nothing left to run.
    forward(&migrator, 1).await;
    check("L492", &mig::current_version(&migrator).await);
}

#[tokio::test]
async fn migrator__test_only_loads_pending_migrations() {
    let m = Mig::new().await;
    create_version(&m, 1).await;
    let migrator = Migrator::new(m.db(), sensors(3));
    let calls = migrator.up().await.map(|a| mig::calls(&a));
    check("L504", &calls);
}

#[tokio::test]
async fn migrator__test_get_all_versions() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L513", &all_versions(&migrator).await);
    for key in ["L516", "L519", "L522"] {
        migrator
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
        check(key, &all_versions(&migrator).await);
    }
}

#[tokio::test]
async fn migrator__test_migrator_with_missing_version_numbers() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), named(&[(1, "foo"), (2, "bar")]));
    // `Migrator.new(:up, list, .., target).run` is `Migrator::run`: a target no
    // migration has, 0 included, is `UnknownMigrationVersionError`.
    for (key, target) in [("L66", 3), ("L71", -1), ("L76", 0)] {
        check_err(key, &migrator.run(target, Direction::Up).await);
    }
    // `.migrate` is `up_to`: 0 would be valid there, 3 and -1 are not.
    for (key, target) in [("L81", 3), ("L86", -1)] {
        check_err(key, &migrator.up_to(target).await);
    }
}

#[tokio::test]
async fn migrator__test_migrator_verbosity() {
    let m = Mig::new().await;
    // `Migration.verbose = true`; `message_count` is the lines the migrator wrote.
    let migrator = Migrator::new(m.db(), sensors(3)).verbose(true);
    migrator
        .up_to(1)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    check("L370", &migrator.take_messages().len());
    migrator
        .down_to(0)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L375", &migrator.take_messages().len());
}

#[tokio::test]
async fn migrator__test_migrator_verbosity_off() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3)).verbose(false);
    migrator
        .up_to(1)
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    check("L383", &migrator.messages().len());
    migrator
        .down_to(0)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L385", &migrator.messages().len());
}

#[tokio::test]
async fn migrator__test_migrator_output_when_running_multiple_migrations() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(3));
    let ran = |applied: loco_orm::Result<Vec<Applied>>| {
        applied.unwrap_or_else(|e| panic!("migrate: {e}")).len()
    };
    check("L429", &ran(migrator.up().await));
    // Nothing migrated from a duplicate run.
    check("L433", &ran(migrator.up().await));
    let undone = migrator
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("rollback: {e}"));
    let down = undone.iter().filter(|a| a.direction == Direction::Down);
    check("L436", &down.count());
}

#[tokio::test]
async fn migrator__test_migrator_output_when_running_single_migration() {
    let m = Mig::new().await;
    let migrator = Migrator::new(m.db(), sensors(1));
    let result = migrator.run(1, Direction::Up).await;
    check(
        "L446",
        &result.ok().flatten().map(|a| a.version.to_string()),
    );
}

// ---- known gaps (D229) -----------------------------------------------------------------

#[tokio::test]
#[allow(unused_variables)]
async fn migrator__test_finds_migrations() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["valid"]);
    let one = tree.path("valid");
    let dirs = [one.as_path()];
    let migrations = Migrations::from_dirs(&dirs).unwrap_or_else(|e| panic!("from_dirs: {e}"));
    let list = migrations.list();
    if list.len() != 3 {
        panic!("expected 3 migrations, found {}", list.len());
    }
    for i in 0..3 {
        check(&format!("L96#{i}"), &list.get(i).map(|m| m.0));
        check(&format!("L97#{i}"), &list.get(i).map(|m| class_name(&m.1)));
    }
}

#[tokio::test]
#[allow(unused_variables)]
async fn migrator__test_finds_migrations_in_subdirectories() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["valid_with_subdirectories"]);
    let one = tree.path("valid_with_subdirectories");
    let dirs = [one.as_path()];
    let migrations = Migrations::from_dirs(&dirs).unwrap_or_else(|e| panic!("from_dirs: {e}"));
    let list = migrations.list();
    if list.len() != 3 {
        panic!("expected 3 migrations, found {}", list.len());
    }
    for i in 0..3 {
        check(&format!("L105#{i}"), &list.get(i).map(|m| m.0));
        check(&format!("L106#{i}"), &list.get(i).map(|m| class_name(&m.1)));
    }
}

#[tokio::test]
#[allow(unused_variables)]
async fn migrator__test_finds_migrations_from_two_directories() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["valid_with_timestamps", "to_copy_with_timestamps"]);
    let (one, two) = (
        tree.path("valid_with_timestamps"),
        tree.path("to_copy_with_timestamps"),
    );
    let dirs = [one.as_path(), two.as_path()];
    let migrations = Migrations::from_dirs(&dirs).unwrap_or_else(|e| panic!("from_dirs: {e}"));
    let list = migrations.list();
    if list.len() != 5 {
        panic!("expected 5 migrations, found {}", list.len());
    }
    for i in 0..5 {
        check(&format!("L119#{i}"), &list.get(i).map(|m| m.0));
        check(&format!("L120#{i}"), &list.get(i).map(|m| class_name(&m.1)));
    }
}

#[tokio::test]
#[allow(unused_variables)]
async fn migrator__test_finds_migrations_in_numbered_directory() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["10_urban"]);
    let migrations =
        Migrations::from_dir(tree.path("10_urban")).unwrap_or_else(|e| panic!("from_dir: {e}"));
    let list = migrations.list();
    check("L126", &list.first().map(|m| m.0));
    check("L127", &list.first().map(|m| class_name(&m.1)));
}

#[tokio::test]
#[allow(unused_variables)]
async fn migrator__test_relative_migrations() {
    let m = Mig::new().await;
    // `Dir.chdir(MIGRATIONS_ROOT) { MigrationContext.new("valid") }`: the path "valid" read
    // relative to a base directory.
    let tree = mig::FixtureTree::new(&["valid"]);
    let migrations = Migrations::from_dir_in(tree.path(""), "valid")
        .unwrap_or_else(|e| panic!("from_dir_in: {e}"));
    let found = migrations
        .list()
        .into_iter()
        .find(|m| class_name(&m.1) == "ValidPeopleHaveLastNames");
    loco_orm_conformance::oracle::check_held("L138", &["assert"], found.is_some());
}

#[tokio::test]
async fn migrator__test_migrations_status_in_subdirectories() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["valid_with_subdirectories"]);
    let migrations = Migrations::from_dir(tree.path("valid_with_subdirectories"))
        .unwrap_or_else(|e| panic!("from_dir: {e}"));
    create_version(&m, 2).await;
    create_version(&m, 10).await;
    let status = Migrator::new(m.db(), migrations).status().await;
    check("L205", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn migrator__test_migrations_status_with_schema_define_in_subdirectories() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["valid_with_subdirectories"]);
    let migrations = Migrations::from_dir(tree.path("valid_with_subdirectories"))
        .unwrap_or_else(|e| panic!("from_dir: {e}"));
    let migrator = Migrator::new(m.db(), migrations);
    // `Schema.define(version: 3) {}` records version 3 and the ones below it, which are all; a
    // loaded schema that names no version does the same.
    migrator
        .load_schema(|_| {})
        .await
        .unwrap_or_else(|e| panic!("load_schema: {e}"));
    let status = migrator.status().await;
    check("L221", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn migrator__test_migrations_status_from_two_directories() {
    let m = Mig::new().await;
    let tree = mig::FixtureTree::new(&["valid_with_timestamps", "to_copy_with_timestamps"]);
    let dirs = [
        tree.path("valid_with_timestamps"),
        tree.path("to_copy_with_timestamps"),
    ];
    let dirs: Vec<&std::path::Path> = dirs.iter().map(std::path::PathBuf::as_path).collect();
    let migrations = Migrations::from_dirs(&dirs).unwrap_or_else(|e| panic!("from_dirs: {e}"));
    create_version(&m, 20_100_101_010_101).await;
    create_version(&m, 20_160_528_010_101).await;
    let status = Migrator::new(m.db(), migrations).status().await;
    check("L236", &status.map(|s| migrations_status(&s)));
}

// A row that was `na(R13)` (unit XN, D3303): `migration/logger_test.rb`.
#[tokio::test]
async fn migration__logger__test_migration_should_be_run_without_logger() {
    use loco_orm_conformance::oracle::check_holds;
    let m = Mig::new().await;
    // `ActiveRecord::Base.logger = nil`: no `tracing` subscriber is installed here, so the
    // runner's log events go nowhere.
    let migrated = Migrator::new(m.db(), sensors(3)).up().await;
    check_holds("L34", migrated.is_ok());
}

/// Two migrations of one name. `migrations!` lists modules, so the duplicate comes from two files.
#[tokio::test]
async fn migrator__test_migrator_with_duplicate_names() {
    let _m = Mig::new().await;
    let tree = mig::FixtureTree::new(&[]);
    for file in ["1_chunky.rb", "2_chunky.rb"] {
        std::fs::write(tree.path(file), "").unwrap();
    }
    let refused = Migrations::from_dir(tree.root()).map(|_| ());
    check_held(
        "L51",
        &["assert_raises"],
        matches!(refused, Err(loco_orm::Error::Configuration(_))),
    );
    // Rails: "Multiple migrations have the name Chunky.".
    let message = refused.unwrap_err().to_string();
    check_held(
        "L55",
        &["assert_match"],
        message.contains("two migrations are named Chunky"),
    );
}

/// Two migrations of one version in a list made at run time (`migrations!` refuses them when it
/// compiles). Rails refuses the list in `Migrator.new`, loco-orm when it is run: neither has run.
#[tokio::test]
async fn migrator__test_migrator_with_duplicate_versions() {
    let m = Mig::new().await;
    let makes = |table: &'static str| Step::new(move |s| s.create_table(table, |_| {}));
    let list = Migrations::new()
        .add(1, "foo", makes("foos"))
        .add(1, "bar", makes("bars"));
    let refused = Migrator::new(m.db(), list).up().await.map(|_| ());
    let ran = m.execute("SELECT 1 FROM foos").await.is_ok()
        || m.execute("SELECT 1 FROM bars").await.is_ok();
    check_held(
        "L59",
        &["assert_raises"],
        matches!(&refused, Err(loco_orm::Error::Configuration(message))
            if message == "two migrations have version 1")
            && !ran,
    );
}
