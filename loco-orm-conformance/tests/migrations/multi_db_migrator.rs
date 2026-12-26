//! `multi_db_migrator_test.rb`.
//!
//! Rails' two connections (`@pool_a`, `@pool_b`) are two scratch databases, `Mig::new` and
//! `Mig::secondary`. The fixture directories are `valid/` (three migrations) and `to_copy/`
//! (two); see `migrator.rs` for the single-database ports.
use crate::migrator::{forward, migrations_status};
use loco_orm::migrate::{
    class_name, MigrationState, Migrations, Migrator, SchemaMigration, Status,
};
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::{self, Mig, Step};
use loco_orm_conformance::oracle::{check_held, check_passes, Dialect};
use loco_orm_conformance::prelude::*;

fn named(list: &[(i64, &str)]) -> Migrations {
    list.iter().fold(Migrations::new(), |m, (v, name)| {
        m.add(*v, name, Step::new(|_| {}))
    })
}

fn sensors(count: i64) -> Migrations {
    (1..=count).fold(Migrations::new(), |m, v| {
        m.add(v, &format!("sensor_{v}"), Step::new(|_| {}))
    })
}

/// The migrations of the fixture directory `name` (`@path_a` is `valid`, `@path_b` `to_copy`).
fn fixture(name: &str) -> Migrations {
    let tree = mig::FixtureTree::new(&[name]);
    Migrations::from_dir(tree.path(name)).unwrap_or_else(|e| panic!("from_dir: {e}"))
}

/// `@schema_migration.create_version(v)`: record a version without running it.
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

async fn all_versions(migrator: &Migrator<'_>) -> loco_orm::Result<Vec<i64>> {
    Ok(migrator
        .status()
        .await?
        .iter()
        .filter(|s| s.state != MigrationState::Pending)
        .map(|s| s.version)
        .collect())
}

/// Rails' `ARUnit2Model`, the abstract class of the second database.
const ARUNIT2: Base = Base("ARUnit2Model");

#[tokio::test]
async fn multi_db_migrator__test_schema_migration_is_different_for_different_connections() {
    let a = Mig::new().await;
    let b = a.secondary().await;
    // `pool.schema_migration.create_table`, then a version in the first alone: each pool has its own ledger.
    let ledger = SchemaMigration::new();
    for m in [&a, &b] {
        ledger.create_table(m.db()).await.unwrap();
    }
    ledger.create_version(a.db(), "1").await.unwrap();
    let (of_a, of_b) = (
        ledger.versions(a.db()).await.unwrap(),
        ledger.versions(b.db()).await.unwrap(),
    );
    check_held("L72", &["refute_equal"], of_a.len() == 1 && of_b.is_empty());
    let registry = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, a.db().clone())
        .connect(ARUNIT2, ShardKey::DEFAULT, b.db().clone());
    let pool = |base| registry.route(base, &Scope::new()).unwrap();
    let (pool_a, pool_b) = (pool(Base::ROOT), pool(ARUNIT2));
    check_held(
        "L73",
        &["refute_equal"],
        pool_a.pool_id() != pool_b.pool_id()
            && pool_a.pool_id() == a.db().pool_id(Role::Writing)
            && pool_b.pool_id() == b.db().pool_id(Role::Writing),
    );
    check("L74", &registry.connection_specification_name(Base::ROOT).0);
    check("L75", &registry.connection_specification_name(ARUNIT2).0);
}

#[tokio::test]
async fn multi_db_migrator__test_finds_migrations() {
    let _m = Mig::new().await;
    for (name, count, [version, class]) in
        [("valid", 3, ["L80", "L81"]), ("to_copy", 2, ["L85", "L86"])]
    {
        let found = fixture(name).list();
        for i in 0..count {
            check(&format!("{version}#{i}"), &found.get(i).map(|m| m.0));
            check(
                &format!("{class}#{i}"),
                &found.get(i).map(|m| class_name(&m.1)),
            );
        }
    }
}

#[tokio::test]
async fn multi_db_migrator__test_migrations_status() {
    let a = Mig::new().await;
    let b = a.secondary().await;
    create_version(&a, 2).await;
    create_version(&a, 10).await;
    let status = Migrator::new(a.db(), fixture("valid")).status().await;
    check("L94", &status.map(|s| migrations_status(&s)));

    create_version(&b, 4).await;
    let status = Migrator::new(b.db(), fixture("to_copy")).status().await;
    check("L103", &status.map(|s| migrations_status(&s)));
}

#[tokio::test]
async fn multi_db_migrator__test_get_all_versions() {
    let a = Mig::new().await;
    let b = a.secondary().await;
    let migrator = Migrator::new(a.db(), sensors(3));
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L115", &all_versions(&migrator).await);
    for key in ["L118", "L121", "L124"] {
        migrator
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
        check(key, &all_versions(&migrator).await);
    }

    let migrator = Migrator::new(b.db(), sensors(2));
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L130", &all_versions(&migrator).await);
    for key in ["L133", "L136"] {
        migrator
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
        check(key, &all_versions(&migrator).await);
    }
}

#[tokio::test]
async fn multi_db_migrator__test_finds_pending_migrations() {
    let a = Mig::new().await;
    let b = a.secondary().await;
    for (m, size_key, first_key) in [(&a, "L144", "L145"), (&b, "L151", "L152")] {
        create_version(m, 1).await;
        let migrator = Migrator::new(m.db(), named(&[(1, "foo"), (3, "bar")]));
        let pending: Option<Vec<Status>> = migrator.status().await.ok().map(|all| {
            all.into_iter()
                .filter(|s| s.state == MigrationState::Pending)
                .collect()
        });
        check(size_key, &pending.as_ref().map(Vec::len));
        // `migration_list.last`, the `Migration` object itself.
        let last =
            pending.is_some_and(|p| p.first().is_some_and(|s| s.version == 3 && s.name == "bar"));
        check_passes(first_key, last);
    }
}

#[tokio::test]
async fn multi_db_migrator__test_migrator_db_has_no_schema_migrations_table() {
    let mut a = Mig::new().await;
    let mut b = a.secondary().await;
    for (m, before, after) in [(&mut a, "L160", "L162"), (&mut b, "L169", "L171")] {
        // `@schema_migration.drop_table`: the scratch database has none yet.
        check(before, &m.catalog().table_exists("schema_migrations").await);
        let migrator = Migrator::new(m.db(), sensors(3));
        migrator
            .up_to(1)
            .await
            .unwrap_or_else(|e| panic!("up_to: {e}"));
        let exists = m.catalog().table_exists("schema_migrations").await;
        check(after, &exists);
        Migrator::new(m.db(), sensors(3))
            .down(1)
            .await
            .unwrap_or_else(|e| panic!("rollback: {e}"));
    }
}

#[tokio::test]
async fn multi_db_migrator__test_migrator_forward() {
    if known_gap(Dialect::Sqlite, "migrator-forward")
        || known_gap(Dialect::Postgres, "migrator-forward")
    {
        return;
    }
    let a = Mig::new().await;
    let b = a.secondary().await;
    for (m, keys) in [
        (&a, ["L179", "L182", "L185"]),
        (&b, ["L190", "L193", "L196"]),
    ] {
        let migrator = Migrator::new(m.db(), sensors(3));
        migrator
            .up_to(1)
            .await
            .unwrap_or_else(|e| panic!("up_to: {e}"));
        check(keys[0], &mig::current_version(&migrator).await);
        forward(&migrator, 2).await;
        check(keys[1], &mig::current_version(&migrator).await);
        // `forward`: nothing left to run.
        forward(&migrator, 1).await;
        check(keys[2], &mig::current_version(&migrator).await);
    }
}

// ---- the internal metadata of the second database (D229) --------------------------------

#[tokio::test]
async fn multi_db_migrator__test_internal_metadata_stores_environment() {
    // `@schema_migration_b`, `@internal_metadata_b`: the second database.
    let a = Mig::new().await;
    let b = a.secondary().await;
    let migrator = Migrator::new(b.db(), fixture("valid")).environment("arunit");
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrator.up: {e}"));
    let stored = loco_orm::migrate::InternalMetadata::new()
        .get(b.db(), "environment")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"));
    check("L205", &stored);
    migrator
        .down_to(0)
        .await
        .unwrap_or_else(|e| panic!("migrator.down: {e}"));
}
